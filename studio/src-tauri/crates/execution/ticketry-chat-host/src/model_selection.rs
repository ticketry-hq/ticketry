//! Maps a launch binding's provider, model and reasoning to T3's
//! `modelSelection` (D-8): claude takes option `effort`, codex
//! `reasoningEffort` and Antigravity `thought_level`, values passed verbatim. The instance is the driver's
//! default until the launch picks an account (`provider_account`). A
//! binding with no model gets the per-provider default Phase 0 ran on.
//! Provider and profile refusals come earlier (`admit_chat_ticket`).

use serde_json::{json, Value};

use crate::orchestration_commands::ProviderInstance;

/// A provider the chat host cannot run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChatMaterialError {
    pub(crate) provider: String,
}

impl std::fmt::Display for ChatMaterialError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "The chat host cannot run {}.", self.provider)
    }
}

/// T3's `modelSelection` for one thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModelSelection {
    pub(crate) provider: ProviderInstance,
    /// The T3 instance of `provider` it runs on.
    pub(crate) instance_id: String,
    pub(crate) model: String,
    /// `(id, value)` pairs, in order.
    pub(crate) options: Vec<(String, String)>,
}

impl ModelSelection {
    /// The wire form; `options` is left out when there is none.
    pub(crate) fn to_value(&self) -> Value {
        let mut value = json!({"instanceId": self.instance_id, "model": self.model});
        if !self.options.is_empty() {
            value["options"] = self
                .options
                .iter()
                .map(|(id, value)| json!({"id": id, "value": value}))
                .collect();
        }
        value
    }
}

/// The model a chat launch uses when launch authority resolved none.
pub(crate) fn default_model(provider: ProviderInstance) -> &'static str {
    match provider {
        ProviderInstance::ClaudeAgent => "claude-haiku-5-5",
        ProviderInstance::Codex => "gpt-6-luna",
        ProviderInstance::Antigravity => "gemini-4-neon",
    }
}

pub(crate) fn provider_instance(provider: &str) -> Option<ProviderInstance> {
    match provider {
        "claude" => Some(ProviderInstance::ClaudeAgent),
        "codex" => Some(ProviderInstance::Codex),
        "agy" => Some(ProviderInstance::Antigravity),
        _ => None,
    }
}

pub(crate) fn model_selection(
    provider: &str,
    model: Option<&str>,
    reasoning: Option<&str>,
) -> Result<ModelSelection, ChatMaterialError> {
    let instance = provider_instance(provider).ok_or_else(|| ChatMaterialError {
        provider: provider.to_owned(),
    })?;
    Ok(ModelSelection {
        provider: instance,
        instance_id: instance.as_str().to_owned(),
        model: model
            .filter(|model| !model.trim().is_empty())
            .unwrap_or_else(|| default_model(instance))
            .to_owned(),
        options: reasoning
            .filter(|reasoning| !reasoning.trim().is_empty())
            .map(|reasoning| vec![(instance.effort_option().to_owned(), reasoning.to_owned())])
            .unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_provider_maps_with_and_without_model_and_reasoning() {
        let cases = [
            (
                ("claude", Some("claude-haiku-5-5"), Some("low")),
                json!({"instanceId": "claudeAgent", "model": "claude-haiku-5-5",
                       "options": [{"id": "effort", "value": "low"}]}),
            ),
            (
                ("claude", None, None),
                json!({"instanceId": "claudeAgent", "model": "claude-haiku-5-5"}),
            ),
            (
                ("codex", Some("gpt-6"), Some("high")),
                json!({"instanceId": "codex", "model": "gpt-6",
                       "options": [{"id": "reasoningEffort", "value": "high"}]}),
            ),
            (
                ("codex", None, None),
                json!({"instanceId": "codex", "model": "gpt-6-luna"}),
            ),
            (
                ("agy", Some("claude-opus-5-5"), Some("high")),
                json!({"instanceId": "antigravity", "model": "claude-opus-5-5",
                       "options": [{"id": "thought_level", "value": "high"}]}),
            ),
        ];
        for ((provider, model, reasoning), expected) in cases {
            assert_eq!(
                model_selection(provider, model, reasoning)
                    .unwrap()
                    .to_value(),
                expected,
                "{provider} {model:?} {reasoning:?}"
            );
        }
    }

    #[test]
    fn another_provider_is_refused() {
        assert_eq!(
            model_selection("gemini", None, None).unwrap_err(),
            ChatMaterialError {
                provider: "gemini".into()
            }
        );
    }
}
