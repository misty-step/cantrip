//! Keep the picker and provider payloads on the same set of levels.
//! Direct Gemini uses thinkingLevel (thinkingBudget on 2.5). Gemini via
//! OpenRouter uses the same reasoning.effort contract as its other models.

use super::{Provider, catalog};

pub(crate) fn levels(model: &str) -> &'static [&'static str] {
    if model.is_empty() {
        return &[];
    }
    if catalog::cleanup_provider(model) == Provider::OpenRouter {
        return &[
            "default", "none", "minimal", "low", "medium", "high", "xhigh", "max",
        ];
    }
    let id = catalog::display_id(model);
    let family = |names: &[&str]| {
        names.iter().any(|name| {
            id.strip_prefix(name)
                .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with('-'))
        })
    };
    if family(&["gemini-4-neon", "gemini-4-hydrogen"]) {
        &["default", "low", "medium", "high", "xhigh"]
    } else if family(&[
        "gemini-4-carbon",
        "gemini-4-argon",
        "gemini-3.8-flash",
        "gemini-3.1-pro",
        "gemini-2.5-pro",
    ]) {
        &["default", "low", "medium", "high"]
    } else if family(&["gemini-3-pro"]) {
        &["default", "low", "high"]
    } else if family(&[
        "gemini-3-flash",
        "gemini-3.6-flash",
        "gemini-3.5-flash-lite",
        "gemini-3.1-flash-lite",
    ]) {
        &["default", "minimal", "low", "medium", "high"]
    } else if family(&["gemini-2.5-flash"]) {
        &["default", "none", "low", "medium", "high"]
    } else {
        &[]
    }
}

pub(super) fn gemini_config(model: &str, effort: &str) -> Option<serde_json::Value> {
    if effort == "default" || !levels(model).contains(&effort) {
        return None;
    }
    if catalog::display_id(model).starts_with("gemini-2.5-") {
        let budget = match effort {
            "none" => 0,
            "low" => 1024,
            "medium" => 4096,
            "high" => 8192,
            _ => return None,
        };
        Some(serde_json::json!({ "thinkingBudget": budget }))
    } else {
        Some(serde_json::json!({ "thinkingLevel": effort.to_ascii_uppercase() }))
    }
}

// For an explicit thinking request, allow extra generation time and use
// the provider's output limit. Otherwise a short passage can spend the
// entire normal answer allowance on reasoning before writing a word.
pub(super) fn extended(effort: &str) -> bool {
    matches!(effort, "low" | "medium" | "high" | "xhigh" | "max")
}
