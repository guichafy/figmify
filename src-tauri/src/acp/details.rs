//! A display-only projection of the session. Never forward arbitrary _meta,
//! launch arguments, MCP server definitions or environment variables.
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionDetails {
    pub options: Vec<Setting>,
    pub usage: Option<Usage>,
    pub commands: Option<Vec<Command>>,
    pub plugins: Option<Vec<Plugin>>,
    pub capabilities: Vec<String>,
    pub mcp_tools: Vec<String>,
}

fn default_option_type() -> String {
    "select".into()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    pub id: String,
    pub name: String,
    pub category: Option<String>,
    pub current: String,
    pub choices: Vec<Choice>,
    #[serde(default = "default_option_type")]
    pub option_type: String,
    #[serde(skip)]
    from_config_options: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub(super) value: String,
    name: String,
    group: Option<String>,
    description: Option<String>,
    supports_images: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Usage {
    used: u64,
    size: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Command {
    name: String,
    category: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Plugin {
    name: String,
    version: Option<String>,
    skills: Vec<String>,
}

fn label(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.chars().take(256).collect())
}

fn items(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten().take(2048)
}

fn choices(values: &Value, key: &str) -> Vec<Choice> {
    let mut result = Vec::new();
    for item in items(values) {
        let (group, entries) = match item["options"].as_array() {
            Some(entries) => (label(&item["name"]), entries.as_slice()),
            None => (None, std::slice::from_ref(item)),
        };
        for entry in entries {
            let Some(value) = label(&entry[key]) else {
                continue;
            };
            result.push(Choice {
                name: label(&entry["name"]).unwrap_or_else(|| value.clone()),
                value,
                group: group.clone(),
                description: label(&entry["description"]),
                supports_images: entry["_meta"]["cognition.ai/supportsImages"].as_bool(),
            });
            if result.len() == 2048 {
                return result;
            }
        }
    }
    result
}

// Do not display credential fields offered by third-party ACP extensions.
fn sensitive(text: &str) -> bool {
    let key = text.to_ascii_lowercase().replace([' ', '-', '_', '.'], "");
    key.ends_with("token")
        || [
            "password",
            "secret",
            "apikey",
            "credential",
            "bearer",
            "privatekey",
            "authorization",
            "cookie",
        ]
        .iter()
        .any(|part| key.contains(part))
}

fn settings(values: &Value) -> Vec<Setting> {
    items(values)
        .filter_map(|option| {
            let id = label(&option["id"])?;
            let name = label(&option["name"]).unwrap_or_else(|| id.clone());
            if sensitive(&id) || sensitive(&name) {
                return None;
            }
            let value = &option["currentValue"];
            let current = match value {
                Value::Bool(_) | Value::Number(_) => value.to_string(),
                _ => label(value)?,
            };
            let option_type = if option["type"].as_str() == Some("boolean") || value.is_boolean() {
                "boolean".into()
            } else {
                default_option_type()
            };
            Some(Setting {
                id,
                name,
                current,
                category: label(&option["category"]),
                choices: choices(&option["options"], "value"),
                option_type,
                from_config_options: true,
            })
        })
        .take(128)
        .collect()
}

impl Setting {
    fn matches(&self, key: &str) -> bool {
        self.category.as_deref() == Some(key) || self.id == key
    }
}

fn capabilities(value: &Value, prefix: &str, output: &mut Vec<String>) {
    let Some(fields) = value.as_object() else {
        return;
    };
    for (name, field) in fields {
        if sensitive(name) || output.len() >= 256 {
            continue;
        }
        let path = format!("{prefix}{name}");
        if field == true || field.as_object().is_some_and(|o| o.is_empty()) {
            output.push(path);
        } else if prefix.is_empty()
            && matches!(
                name.as_str(),
                "promptCapabilities" | "mcpCapabilities" | "sessionCapabilities" | "_meta"
            )
        {
            capabilities(field, &format!("{path}."), output);
        } else if field.is_object() && !name.starts_with('_') {
            output.push(path);
        }
    }
}

impl SessionDetails {
    pub(super) fn new(init: &Value, session: &Value) -> Self {
        let mut details = Self {
            options: settings(&session["configOptions"]),
            ..Default::default()
        };
        capabilities(&init["agentCapabilities"], "", &mut details.capabilities);
        // Older hosts may supply only models/modes or mix them with configOptions.
        for (key, list, current, available, id_key) in [
            (
                "model",
                "models",
                "currentModelId",
                "availableModels",
                "modelId",
            ),
            ("mode", "modes", "currentModeId", "availableModes", "id"),
        ] {
            if !details.options.iter().any(|o| o.matches(key)) {
                if let Some(current) = label(&session[list][current]) {
                    details.options.push(Setting {
                        id: key.into(),
                        name: key.into(),
                        category: Some(key.into()),
                        current,
                        choices: choices(&session[list][available], id_key),
                        option_type: default_option_type(),
                        from_config_options: false,
                    });
                }
            }
        }
        details
    }

    pub(super) fn option(&self, id: &str) -> Option<&Setting> {
        self.options.iter().find(|o| o.id == id)
    }

    pub(super) fn mode_option_id(&self) -> Option<&str> {
        self.options
            .iter()
            .find(|o| o.from_config_options && o.matches("mode"))
            .map(|o| o.id.as_str())
    }

    pub(super) fn model_option_id(&self) -> Option<&str> {
        self.options
            .iter()
            .find(|o| o.from_config_options && o.matches("model"))
            .map(|o| o.id.as_str())
    }

    pub(super) fn is_mode_option(&self, id: &str) -> bool {
        self.options.iter().any(|o| o.id == id && o.matches("mode")) || id == "mode"
    }

    pub(super) fn is_model_option(&self, id: &str) -> bool {
        self.options.iter().any(|o| o.id == id && o.matches("model")) || id == "model"
    }

    pub(super) fn mode_choices(&self) -> Vec<&str> {
        self.options
            .iter()
            .find(|o| o.matches("mode"))
            .map(|o| o.choices.iter().map(|c| c.value.as_str()).collect())
            .unwrap_or_default()
    }

    pub(super) fn apply_options_response(&mut self, value: &Value) -> bool {
        if !value["configOptions"].is_array() {
            return false;
        }
        self.apply(Change::Settings(settings(&value["configOptions"])));
        true
    }

    pub(super) fn mode(&self) -> Option<&str> {
        self.options
            .iter()
            .find(|o| o.matches("mode"))
            .map(|o| o.current.as_str())
    }

    pub(super) fn offers_mode(&self, id: &str) -> bool {
        self.options
            .iter()
            .any(|o| o.matches("mode") && o.choices.iter().any(|choice| choice.value == id))
    }

    pub fn model(&self) -> Option<&str> {
        self.options
            .iter()
            .find(|o| o.matches("model"))
            .map(|o| o.current.as_str())
    }

    /// Some agents keep the reasoning level apart from the model, whose name then has another one.
    pub fn thought_level(&self) -> Option<&str> {
        self.options
            .iter()
            .find(|o| o.category.as_deref() == Some("thought_level") || o.id == "thought_level")
            .map(|o| o.choices.iter().find(|c| c.value == o.current).map_or(o.current.as_str(), |c| c.name.as_str()))
    }

    pub(super) fn apply(&mut self, change: Change) {
        match change {
            Change::Settings(options) => {
                let old = self.model().map(str::to_owned);
                self.options = options;
                if old.as_deref() != self.model() {
                    self.usage = None;
                }
            }
            Change::Mode(current) => {
                if let Some(mode) = self.options.iter_mut().find(|o| o.matches("mode")) {
                    mode.current = current;
                } else {
                    self.options.push(Setting {
                        id: "mode".into(),
                        name: "mode".into(),
                        category: Some("mode".into()),
                        current,
                        choices: vec![],
                        option_type: default_option_type(),
                        from_config_options: false,
                    });
                }
            }
            Change::Usage(usage) => self.usage = Some(usage),
            Change::Commands(commands) => self.commands = Some(commands),
            Change::Plugins(plugins) => self.plugins = Some(plugins),
        }
    }
}

pub(super) enum Change {
    Settings(Vec<Setting>),
    Mode(String),
    Usage(Usage),
    Commands(Vec<Command>),
    Plugins(Vec<Plugin>),
}

impl Change {
    pub(super) fn parse(update: &Value) -> Option<Self> {
        Some(match update["sessionUpdate"].as_str()? {
            "config_option_update" if update["configOptions"].is_array() => {
                Self::Settings(settings(&update["configOptions"]))
            }
            "current_mode_update" => Self::Mode(label(&update["currentModeId"])?),
            "usage_update" => Self::Usage(Usage {
                used: update["used"].as_u64()?,
                size: update["size"].as_u64().filter(|n| *n > 0)?,
            }),
            "available_commands_update" if update["availableCommands"].is_array() => {
                Self::Commands(
                    items(&update["availableCommands"])
                        .filter_map(|cmd| {
                            Some(Command {
                                name: label(&cmd["name"])?,
                                category: label(&cmd["_meta"]["cognition.ai/category"]),
                                description: label(&cmd["description"]),
                            })
                        })
                        .collect(),
                )
            }
            "session_info_update" => {
                let plugins = &update["_meta"]["cognition.ai/activatedPlugins"];
                plugins.as_array()?;
                Self::Plugins(
                    items(plugins)
                        .filter_map(|p| {
                            Some(Plugin {
                                name: label(&p["name"])?,
                                version: label(&p["version"]),
                                skills: items(&p["resources"]["skills"])
                                    .filter_map(|s| label(&s["name"]))
                                    .collect(),
                            })
                        })
                        .collect(),
                )
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn config_excludes_credentials_without_hiding_token_budgets() {
        let options = settings(&json!([
            {"id":"github.token","currentValue":"PRIVATE"},
            {"id":"example","name":"API Key","currentValue":"PRIVATE"},
            {"id":"max_tokens","currentValue":500}
        ]));
        assert_eq!(options.len(), 1);
        assert_eq!(options[0].current, "500");
    }

    #[test]
    fn legacy_and_dynamic_options_keep_context_separate_from_turn_usage() {
        let mut details = SessionDetails::new(
            &json!({"agentCapabilities":{"loadSession":true,"promptCapabilities":{"image":true,"audio":false}}}),
            &json!({
                "models":{"currentModelId":"old","availableModels":[{"modelId":"old","name":"Previous"}]},
                "modes":{"currentModeId":"ask","availableModes":[{"id":"ask","name":"Ask"}]},
            }),
        );
        assert_eq!(details.model(), Some("old"));
        assert_eq!(details.model_option_id(), None);
        assert_eq!(details.mode_option_id(), None);
        assert_eq!(details.options[0].choices[0].name, "Previous");
        assert_eq!(
            details.capabilities,
            ["loadSession", "promptCapabilities.image"]
        );
        details.apply(Change::Mode("code".into()));
        assert_eq!(details.options[1].current, "code");
        assert!(
            Change::parse(&json!({"sessionUpdate":"usage_update","used":0,"size":0})).is_none()
        );
        details.apply(Change::Usage(Usage {
            used: 12,
            size: 100,
        }));
        details.apply(
            Change::parse(
                &json!({"sessionUpdate":"config_option_update","configOptions":[
                    {"id":"custom","category":"model","currentValue":"new"},
                    {"id":"thinking","type":"boolean","currentValue":false}
                ]}),
            )
            .unwrap(),
        );
        assert_eq!(details.model(), Some("new"));
        assert_eq!(details.model_option_id(), Some("custom"));
        assert_eq!(details.options[1].current, "false");
        assert!(details.usage.is_none());
    }

    #[test]
    fn parses_command_descriptions_option_types_and_options_response() {
        let long_desc = "d".repeat(300);
        let parsed = Change::parse(&json!({
            "sessionUpdate": "available_commands_update",
            "availableCommands": [
                {"name": "review", "description": "Revise mudanças locais"},
                {"name": "long", "description": long_desc}
            ]
        }))
        .unwrap();
        let mut details = SessionDetails::new(
            &json!({}),
            &json!({
                "configOptions": [
                    {"id": "perm", "category": "mode", "type": "select", "currentValue": "default", "options": [{"value": "default", "name": "Default"}]},
                    {"id": "llm", "category": "model", "type": "select", "currentValue": "m1", "options": [{"value": "m1", "name": "M1"}, {"value": "m2", "name": "M2"}]},
                    {"id": "fast", "type": "boolean", "currentValue": false}
                ]
            }),
        );
        details.apply(parsed);
        let json_details = serde_json::to_value(&details).unwrap();
        assert_eq!(json_details["commands"][0]["name"], "review");
        assert_eq!(
            json_details["commands"][0]["description"],
            "Revise mudanças locais"
        );
        assert!(json_details["commands"][0]["category"].is_null());
        assert_eq!(
            json_details["commands"][1]["description"]
                .as_str()
                .unwrap()
                .chars()
                .count(),
            256
        );
        assert_eq!(details.option("perm").unwrap().option_type, "select");
        assert_eq!(details.option("fast").unwrap().option_type, "boolean");
        assert_eq!(json_details["options"][0]["optionType"], "select");
        assert_eq!(json_details["options"][2]["optionType"], "boolean");
        assert_eq!(details.mode_option_id(), Some("perm"));
        assert_eq!(details.model_option_id(), Some("llm"));
        assert!(details.is_mode_option("perm"));
        assert!(details.is_mode_option("mode"));
        assert!(!details.is_mode_option("llm"));
        assert!(details.is_model_option("llm"));
        assert!(details.is_model_option("model"));
        assert!(!details.is_model_option("fast"));

        let legacy: Setting = serde_json::from_value(json!({
            "id": "model",
            "name": "Model",
            "category": "model",
            "current": "m1",
            "choices": []
        }))
        .unwrap();
        assert_eq!(legacy.option_type, "select");

        details.apply(Change::Usage(Usage {
            used: 50,
            size: 100,
        }));
        assert!(!details.apply_options_response(&json!({})));
        assert!(details.usage.is_some());

        assert!(details.apply_options_response(&json!({
            "configOptions": [
                {"id": "perm", "category": "mode", "type": "select", "currentValue": "default"},
                {"id": "llm", "category": "model", "type": "select", "currentValue": "m1"},
                {"id": "fast", "type": "boolean", "currentValue": true}
            ]
        })));
        assert_eq!(details.option("fast").unwrap().current, "true");
        assert!(details.usage.is_some());

        assert!(details.apply_options_response(&json!({
            "configOptions": [
                {"id": "perm", "category": "mode", "type": "select", "currentValue": "default"},
                {"id": "llm", "category": "model", "type": "select", "currentValue": "m2"},
                {"id": "fast", "type": "boolean", "currentValue": true}
            ]
        })));
        assert_eq!(details.model(), Some("m2"));
        assert!(details.usage.is_none());
    }
}
