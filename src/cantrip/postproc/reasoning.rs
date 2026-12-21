//! Use the same live capability check for the editor and request body.
use super::catalog;

pub(super) fn supported<'a>(model: &str, effort: &'a str) -> &'a str {
    if effort != "default" && catalog::levels(model).contains(&effort) {
        effort
    } else {
        ""
    }
}

pub(super) fn gemini_config(model: &str, effort: &str) -> Option<serde_json::Value> {
    if supported(model, effort).is_empty() {
        return None;
    }
    if catalog::thinking_budget(model) {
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

// Extended thinking needs additional time. Each route budgets its own output.
pub(super) fn extended(effort: &str) -> bool {
    matches!(effort, "low" | "medium" | "high" | "xhigh" | "max")
}
