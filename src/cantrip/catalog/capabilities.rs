//! Normalize provider metadata once. Missing Google modalities are not a
//! negative answer: keep saved routes, but don't auto-select unknown audio.
use super::{Model, Provider, Task, Value, contains, valid_id};
use std::collections::HashSet;

pub(super) struct Entry {
    pub model: Model,
    speech: Option<bool>,
    cleanup: bool,
    pub dedicated: bool,
    pub levels: Vec<&'static str>,
    /// Empty when the model answers without reasoning unless asked.
    default_level: &'static str,
    pub budget: bool,
    context: u64,
    price: Option<f64>,
}

fn has(list: &Value, value: &str) -> bool {
    list.as_array().is_some_and(|values| {
        values
            .iter()
            .filter_map(Value::as_str)
            .any(|v| v.eq_ignore_ascii_case(value))
    })
}

fn reasoning(provider: Provider, row: &Value) -> Vec<&'static str> {
    let params = &row["supported_parameters"];
    let google = provider == Provider::Gemini;
    let thinking = &row["thinking"];
    let explicit = if google {
        [
            &row["supportedThinkingLevels"],
            &row["thinkingLevels"],
            &thinking["supportedLevels"],
        ]
    } else {
        [
            &row["reasoning"]["supported_efforts"],
            &row["supported_reasoning_efforts"],
            &row["reasoning_efforts"],
        ]
    }
    .into_iter()
    .find(|field| field.is_array());
    if google && (thinking == false || thinking["supported"] == false) {
        return Vec::new();
    }
    let budget = google && row["supportsThinkingBudget"] == true;
    let contract: &[&str] = if google {
        if explicit.is_some() {
            &["minimal", "low", "medium", "high", "xhigh"]
        } else if budget {
            &["none", "low", "medium", "high"]
        } else if thinking == true || thinking["supported"] == true {
            // Common depth choices; a boolean alone does not promise
            // optional intermediate levels or the ability to turn it off.
            &["low", "high"]
        } else {
            return vec![];
        }
    } else if explicit.is_some()
        || ["reasoning", "include_reasoning", "reasoning_effort"]
            .iter()
            .any(|key| contains(params, key))
    {
        &["none", "minimal", "low", "medium", "high", "xhigh", "max"]
    } else {
        return vec![];
    };
    let mut result = vec!["default"];
    result.extend(contract.iter().copied().filter(|level| {
        (*level != "none" || row["reasoning"]["mandatory"] != true)
            && explicit.is_none_or(|values| has(values, level))
    }));
    if result.len() == 1 {
        result.clear();
    }
    result
}

/// How much a model reasons when nobody chose a level. One that can reason but
/// doesn't say how much by default is assumed to need a medium amount of room.
fn default_level(row: &Value, levels: &[&'static str]) -> &'static str {
    let reasoning = &row["reasoning"];
    let off = reasoning["default_enabled"] == false && reasoning["mandatory"] != true;
    if levels.is_empty() || off {
        return "";
    }
    let stated = reasoning["default_effort"].as_str();
    let known = levels.iter().find(|level| Some(**level) == stated);
    known.copied().unwrap_or("medium")
}

impl Entry {
    fn parse(provider: Provider, row: &Value) -> Option<Self> {
        let google = provider == Provider::Gemini;
        let (id, name) = if google {
            (
                row["name"].as_str()?.strip_prefix("models/")?,
                &row["displayName"],
            )
        } else {
            (row["id"].as_str()?, &row["name"])
        };
        if !valid_id(provider, id) {
            return None;
        }
        let name = name
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && s.len() <= 192 && !s.chars().any(char::is_control))
            .unwrap_or(id);
        let model = Model {
            provider,
            id: id.into(),
            name: name.into(),
        };
        let modalities = |key: &str, camel: &str| {
            row["architecture"]
                .get(key)
                .or_else(|| row.get(key))
                .unwrap_or(&row[camel])
        };
        let input = modalities("input_modalities", "inputModalities");
        let output = modalities("output_modalities", "outputModalities");
        let can_generate = if google {
            contains(&row["supportedGenerationMethods"], "generateContent")
        } else {
            // Batch endpoints cannot serve a synchronous dictation request.
            !id.ends_with(":batch")
        };
        let text_out = can_generate
            && ((google && output.is_null())
                || (has(output, "text") && !has(output, "image") && !has(output, "audio")));
        let text_in = has(input, "text") || (google && input.is_null());
        let description = row["description"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let dedicated = google
            && (row["supportsAudioTranscription"] == true
                || contains(&row["supportedGenerationMethods"], "transcribeAudio")
                || description.contains("speech-to-text")
                || description.contains("audio transcription"));
        let speech = if !text_out || !(text_in || dedicated) {
            Some(false)
        } else if !input.is_null() || !google {
            Some(has(input, "audio"))
        } else if let Some(flag) = row["supportsAudioInput"].as_bool() {
            Some(flag)
        } else {
            (dedicated
                || [
                    "accepts audio",
                    "supports audio input",
                    "audio understanding",
                ]
                .iter()
                .any(|phrase| description.contains(phrase)))
            .then_some(true)
        };
        let context = row["context_length"]
            .as_u64()
            .or_else(|| row["inputTokenLimit"].as_u64())
            .unwrap_or_default();
        let price = row["pricing"]["prompt"]
            .as_str()
            .and_then(|s| s.parse::<f64>().ok())
            .filter(|p| p.is_finite() && *p >= 0.);
        let levels = reasoning(provider, row);
        Some(Self {
            model,
            speech,
            cleanup: text_in && text_out && !dedicated,
            dedicated,
            default_level: default_level(row, &levels),
            levels,
            budget: row["supportsThinkingBudget"] == true,
            context,
            price,
        })
    }

    fn supports(&self, task: Task) -> Option<bool> {
        match task {
            Task::Speech => self.speech,
            Task::Cleanup => Some(self.cleanup),
        }
    }
}

#[derive(Default)]
pub(crate) struct Snapshot {
    entries: Vec<Entry>,
    pub(super) retired: HashSet<(Task, String)>,
}

impl Snapshot {
    pub(crate) fn new(provider: Provider, rows: Vec<Value>) -> Self {
        let mut seen = HashSet::new();
        let entries = rows
            .iter()
            .filter_map(|row| Entry::parse(provider, row))
            .filter(|e| seen.insert(e.model.id.clone()))
            .collect();
        Self {
            entries,
            ..Self::default()
        }
    }

    pub(super) fn find(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.model.id == id)
    }

    fn choices(&self, task: Task) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(move |e| {
            e.supports(task) == Some(true)
                && !self
                    .retired
                    .iter()
                    .any(|(t, id)| *t == task && id == &e.model.id)
        })
    }

    pub(crate) fn eligible(&self, task: Task) -> Vec<Model> {
        self.choices(task).map(|e| e.model.clone()).collect()
    }

    pub(crate) fn unavailable(&self, task: Task, saved: &str) -> bool {
        !saved.is_empty()
            && (self.retired.contains(&(task, saved.into()))
                || self
                    .find(saved)
                    .is_none_or(|e| e.supports(task) == Some(false)))
    }

    pub(crate) fn replacement(&self, task: Task, saved: &str) -> Option<Model> {
        if !saved.is_empty() && !self.unavailable(task, saved) {
            return None;
        }
        // Prefer purpose-built speech, then sufficient context for long
        // sections, low prompt cost and larger context. Never rank by slug.
        self.choices(task)
            .min_by(|a, b| {
                let priority = |e: &Entry| (!e.dedicated, e.context < 16384);
                priority(a)
                    .cmp(&priority(b))
                    .then_with(|| {
                        a.price
                            .unwrap_or(f64::MAX)
                            .total_cmp(&b.price.unwrap_or(f64::MAX))
                    })
                    .then_with(|| b.context.cmp(&a.context))
            })
            .map(|e| e.model.clone())
    }

    pub(crate) fn levels(&self, id: &str) -> Vec<&'static str> {
        self.find(id)
            .filter(|e| e.cleanup && !self.unavailable(Task::Cleanup, id))
            .map(|e| e.levels.clone())
            .unwrap_or_default()
    }

    pub(crate) fn default_level(&self, id: &str) -> &'static str {
        self.find(id).map_or("", |e| e.default_level)
    }
}
