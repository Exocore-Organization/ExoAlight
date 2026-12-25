//! Effect definition parsing, validation, catalog lookup, and parameter defaults.
use crate::legacy_xml::XmlNode;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::fmt;
use std::fs;
use std::path::Path;

mod bundled_data {
    include!(concat!(env!("OUT_DIR"), "/effect_catalog_data.rs"));
}

pub const CATEGORIES: &[(&str, &str)] = &[
    ("color", "Color & Light"),
    ("drawing", "Drawing & Edge"),
    ("blur", "Blur"),
    ("distort", "Distortion/Warp"),
    ("procedural", "Procedural"),
    ("3d", "3D"),
    ("move", "Move/Transform"),
    ("repeat", "Repeat"),
    ("key", "Matte/Mask/Key"),
    ("opacity", "Opacity/Visibility"),
    ("text", "Text"),
    ("other", "Other"),
];
const PARAM_KINDS: &[&str] = &[
    "float", "angle", "point", "wheel", "color", "switch", "choice", "text",
];

#[derive(Clone, Debug, PartialEq)]
pub struct EffectParam {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub default: Value,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub percent: bool,
    pub hidden: bool,
    pub options: Vec<String>,
    pub pixels: bool,
    pub unit: String,
    pub layer_time: bool,
    pub after: Option<String>,
    pub legacy_default: Option<Value>,
    pub palette: bool,
    pub slow: u8,
    pub section: Option<String>,
    pub header: bool,
    pub slider: Option<(f32, f32)>,
    pub drag: f32,
    pub show_when: Option<(String, HashSet<i64>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EffectDefinition {
    pub id: String,
    pub key: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub params: Vec<EffectParam>,
    pub sksl: Option<String>,
    pub native: bool,
    pub since: Option<String>,
    pub aliases: Vec<String>,
    pub also_in: Vec<String>,
    pub shortcut: Option<String>,
    pub status: String,
    pub raw: Value,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EffectError {
    Json(String),
    Invalid(String),
    Io(String),
}
impl fmt::Display for EffectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(s) => write!(f, "effect JSON: {s}"),
            Self::Invalid(s) => write!(f, "invalid effect: {s}"),
            Self::Io(s) => write!(f, "effect catalog I/O: {s}"),
        }
    }
}
impl std::error::Error for EffectError {}

impl EffectParam {
    fn parse(key: &str, value: &Value) -> Result<Self, EffectError> {
        let object = value
            .as_object()
            .ok_or_else(|| invalid(key, "parameter must be an object"))?;
        let id = required_string(object, "id", key)?;
        let kind = required_string(object, "type", key)?;
        if !PARAM_KINDS.contains(&kind.as_str()) {
            return Err(invalid(key, &format!("{id}: unknown type {kind}")));
        }
        let default = object
            .get("default")
            .cloned()
            .ok_or_else(|| invalid(key, &format!("{id}: missing default")))?;
        validate_value(key, &id, &kind, &default, object)?;
        let legacy_default = object.get("legacyDefault").cloned();
        if let Some(value) = &legacy_default {
            validate_value(key, &id, &kind, value, object)?;
        }
        let palette = bool_value(object.get("palette"));
        if palette && kind != "text" {
            return Err(invalid(key, &format!("{id}: palette requires text type")));
        }
        let options = object
            .get("options")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let min = number_or(object.get("min"), -f32::MAX);
        let max = number_or(object.get("max"), f32::MAX);
        let step = number_or(object.get("step"), 0.01);
        let slider = match object.get("slider") {
            Some(Value::Array(a)) if a.len() >= 2 => Some((
                number_or(a.first(), f32::NAN),
                number_or(a.get(1), f32::NAN),
            )),
            Some(Value::Bool(true)) => Some((min, max)),
            _ => None,
        }
        .filter(|(lo, hi)| {
            matches!(kind.as_str(), "float" | "angle")
                && lo.is_finite()
                && hi.is_finite()
                && lo < hi
        });
        let show_when = object
            .get("when")
            .and_then(Value::as_object)
            .and_then(|o| o.iter().next())
            .and_then(|(name, values)| {
                values.as_array().map(|items| {
                    (
                        name.clone(),
                        items.iter().filter_map(Value::as_i64).collect(),
                    )
                })
            });
        let slow = object
            .get("slow")
            .and_then(Value::as_u64)
            .unwrap_or(1)
            .clamp(1, 20) as u8;
        let header = bool_value(object.get("header"))
            && kind == "switch"
            && object.get("section").and_then(Value::as_str).is_some();
        let drag = number_or(object.get("drag"), 0.0);
        let drag = if drag.is_finite() && drag > 0.0 {
            drag
        } else {
            0.0
        };
        Ok(Self {
            id: id.clone(),
            label: object
                .get("label")
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .to_owned(),
            kind,
            default,
            min,
            max,
            step,
            percent: bool_value(object.get("percent")),
            hidden: bool_value(object.get("hidden")),
            options,
            pixels: bool_value(object.get("pixels")),
            unit: object
                .get("unit")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            layer_time: bool_value(object.get("layerTime")),
            after: object
                .get("after")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            legacy_default,
            palette,
            slow,
            section: object
                .get("section")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            header,
            slider,
            drag,
            show_when,
        })
    }

    pub fn default_text(&self) -> String {
        match self.kind.as_str() {
            "color" => self
                .default
                .as_str()
                .map(normalize_color)
                .unwrap_or_default(),
            "switch" => bool_value(Some(&self.default)).to_string(),
            "text" => self.default.as_str().unwrap_or("").to_owned(),
            "point" | "wheel" => self
                .default
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(number_value)
                        .map(|v| format!("{v:.6}"))
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_default(),
            _ => number_value(&self.default)
                .map(|v| format!("{v:.6}"))
                .unwrap_or_default(),
        }
    }
}

impl EffectDefinition {
    pub fn parse(json: Value) -> Result<Self, EffectError> {
        let object = json
            .as_object()
            .ok_or_else(|| EffectError::Invalid("definition must be an object".into()))?;
        let key = required_string(object, "id", "effect")?;
        let name = object
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(&key)
            .to_owned();
        let category = required_string(object, "category", &key)?;
        if !CATEGORIES.iter().any(|(id, _)| *id == category) {
            return Err(invalid(&key, &format!("unknown category {category}")));
        }
        let native = bool_value(object.get("native"));
        let sksl = object
            .get("sksl")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned);
        if !native && sksl.is_none() {
            return Err(invalid(&key, "no shader or native implementation"));
        }
        let params_json = object.get("params").and_then(Value::as_array);
        let mut params = Vec::new();
        let mut ids = HashSet::new();
        for value in params_json.into_iter().flatten() {
            let param = EffectParam::parse(&key, value)?;
            if !ids.insert(param.id.clone()) {
                return Err(invalid(&key, &format!("duplicate parameter {}", param.id)));
            }
            if let Some(after) = &param.after {
                if !params.iter().any(|p: &EffectParam| &p.id == after) {
                    return Err(invalid(
                        &key,
                        &format!("{}.after must refer to an earlier parameter", param.id),
                    ));
                }
            }
            params.push(param);
        }
        let aliases = strings(object.get("aliases"));
        let also_in = strings(object.get("also"));
        if let Some(category) = also_in
            .iter()
            .find(|category| !CATEGORIES.iter().any(|(id, _)| id == category))
        {
            return Err(invalid(
                &key,
                &format!("unknown additional category {category}"),
            ));
        }
        if object
            .get("passes")
            .and_then(Value::as_array)
            .is_some_and(|passes| passes.len() > 8)
        {
            return Err(invalid(&key, "more than eight render passes"));
        }
        Ok(Self {
            id: format!("absent.{key}"),
            key,
            name,
            category,
            description: object
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned(),
            params,
            sksl,
            native,
            since: object
                .get("since")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            aliases,
            also_in,
            shortcut: object
                .get("shortcut")
                .and_then(Value::as_str)
                .map(str::to_owned),
            status: "ok".into(),
            raw: json,
        })
    }

    pub fn validate_parameter(&self, id: &str, value: &Value) -> Result<(), EffectError> {
        let param = self
            .params
            .iter()
            .find(|p| p.id == id)
            .ok_or_else(|| invalid(&self.key, &format!("unknown parameter {id}")))?;
        let raw = self.raw["params"]
            .as_array()
            .and_then(|a| a.iter().find(|p| p["id"] == id))
            .and_then(Value::as_object)
            .ok_or_else(|| invalid(&self.key, "missing parameter metadata"))?;
        validate_value(&self.key, id, &param.kind, value, raw)?;
        if matches!(param.kind.as_str(), "float" | "angle")
            && value
                .as_f64()
                .is_some_and(|n| !(param.min..=param.max).contains(&(n as f32)))
        {
            return Err(invalid(&self.key, &format!("{id} out of range")));
        }
        Ok(())
    }

    pub fn available(&self) -> bool {
        self.status == "ok"
    }
    pub fn default_instance(&self) -> XmlNode {
        let mut effect = XmlNode::new("effect")
            .with_attr("id", Some(self.id.as_str()))
            .with_attr("hidden", Some("false"));
        effect.children = self
            .params
            .iter()
            .map(|param| {
                XmlNode::new("property")
                    .with_attr("name", Some(param.id.as_str()))
                    .with_attr("type", Some(param.value_type()))
                    .with_attr("value", Some(param.default_text()))
            })
            .collect();
        effect
    }
}

impl EffectParam {
    pub fn value_type(&self) -> &str {
        match self.kind.as_str() {
            "point" => "vec2",
            "wheel" => "vec3",
            "color" => "color",
            "switch" => "bool",
            "text" => "string",
            _ => "float",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct EffectCatalog {
    pub definitions: Vec<EffectDefinition>,
    by_key: HashMap<String, usize>,
    pub errors: Vec<String>,
}
impl EffectCatalog {
    pub fn bundled() -> Result<Self, EffectError> {
        let mut catalog = Self::default();
        for (key, text) in bundled_data::BUNDLED_EFFECTS {
            let result = serde_json::from_str::<Value>(text)
                .map_err(|error| EffectError::Json(error.to_string()))
                .and_then(EffectDefinition::parse);
            catalog.insert_result(key, result);
        }
        Ok(catalog)
    }

    pub fn load(directory: &Path) -> Result<Self, EffectError> {
        let index_path = directory.join("index.json");
        let index_text = fs::read_to_string(&index_path)
            .map_err(|e| EffectError::Io(format!("{}: {e}", index_path.display())))?;
        let keys: Vec<String> =
            serde_json::from_str(&index_text).map_err(|e| EffectError::Json(e.to_string()))?;
        let mut catalog = Self::default();
        for key in keys {
            if key.contains('/') || key.contains("..") {
                catalog.errors.push(format!("unsafe effect key: {key}"));
                continue;
            }
            let path = directory.join(format!("{key}.json"));
            let result = fs::read_to_string(&path)
                .map_err(|e| EffectError::Io(format!("{}: {e}", path.display())))
                .and_then(|text| {
                    serde_json::from_str::<Value>(&text)
                        .map_err(|e| EffectError::Json(e.to_string()))
                })
                .and_then(EffectDefinition::parse);
            catalog.insert_result(&key, result);
        }
        Ok(catalog)
    }

    fn insert_result(&mut self, key: &str, result: Result<EffectDefinition, EffectError>) {
        match result {
            Ok(definition) => {
                if self.by_key.contains_key(&definition.key) {
                    self.errors
                        .push(format!("duplicate effect key {}", definition.key));
                } else {
                    let index = self.definitions.len();
                    self.by_key.insert(definition.key.clone(), index);
                    self.definitions.push(definition);
                }
            }
            Err(error) => self.errors.push(format!("{key}: {error}")),
        }
    }
    pub fn get(&self, key: &str) -> Option<&EffectDefinition> {
        self.by_key.get(key).and_then(|i| self.definitions.get(*i))
    }
    pub fn search(&self, query: &str) -> Vec<&EffectDefinition> {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return self.definitions.iter().collect();
        }
        let mut hits: Vec<_> = self
            .definitions
            .iter()
            .filter(|effect| {
                effect.name.to_lowercase().contains(&query)
                    || effect.key.contains(&query)
                    || effect
                        .aliases
                        .iter()
                        .any(|a| a.to_lowercase().contains(&query))
                    || effect.description.to_lowercase().contains(&query)
            })
            .collect();
        hits.sort_by_key(|effect| {
            let name = effect.name.to_lowercase();
            if name == query {
                0
            } else if name.starts_with(&query) {
                1
            } else {
                2
            }
        });
        hits
    }
    pub fn by_category(&self, category: &str) -> Vec<&EffectDefinition> {
        self.definitions
            .iter()
            .filter(|effect| {
                effect.category == category || effect.also_in.iter().any(|c| c == category)
            })
            .collect()
    }
}

fn required_string(
    map: &Map<String, Value>,
    key: &str,
    effect: &str,
) -> Result<String, EffectError> {
    map.get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| invalid(effect, &format!("missing string field {key}")))
}
fn invalid(effect: &str, message: &str) -> EffectError {
    EffectError::Invalid(format!("{effect}: {message}"))
}
fn bool_value(value: Option<&Value>) -> bool {
    value
        .and_then(Value::as_bool)
        .or_else(|| value.and_then(Value::as_i64).map(|n| n != 0))
        .unwrap_or(false)
}
fn number_value(value: &Value) -> Option<f64> {
    value.as_f64()
}
fn number_or(value: Option<&Value>, fallback: f32) -> f32 {
    value
        .and_then(number_value)
        .map(|n| n as f32)
        .filter(|v| v.is_finite())
        .unwrap_or(fallback)
}
fn strings(value: Option<&Value>) -> Vec<String> {
    value
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}
fn normalize_color(value: &str) -> String {
    let color = value.to_lowercase();
    if color.len() == 7 {
        format!("#ff{}", &color[1..])
    } else {
        color
    }
}

fn validate_value(
    effect: &str,
    id: &str,
    kind: &str,
    value: &Value,
    object: &Map<String, Value>,
) -> Result<(), EffectError> {
    let valid = match kind {
        "point" => value.as_array().is_some_and(|a| {
            a.len() == 2
                && a.iter()
                    .all(|v| number_value(v).is_some_and(f64::is_finite))
        }),
        "wheel" => value.as_array().is_some_and(|a| {
            a.len() == 3
                && a.iter()
                    .all(|v| number_value(v).is_some_and(f64::is_finite))
        }),
        "color" => value.as_str().is_some_and(|s| {
            let s = normalize_color(s);
            s.len() == 9 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
        }),
        "switch" => value.is_boolean() || value.as_i64().is_some_and(|v| v == 0 || v == 1),
        "text" => value.is_string(),
        "choice" => {
            let options = object.get("options").and_then(Value::as_array);
            value.as_i64().zip(options).is_some_and(|(i, opts)| {
                !opts.is_empty()
                    && i >= 0
                    && (i as usize) < opts.len()
                    && opts.iter().all(Value::is_string)
            })
        }
        _ => value.as_f64().is_some_and(f64::is_finite),
    };
    if valid {
        Ok(())
    } else {
        Err(invalid(effect, &format!("{id}: invalid {kind} default")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_catalog_matches_all_effect_definitions() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/effects");
        let catalog = EffectCatalog::bundled().unwrap();
        assert!(
            catalog.definitions.len() > 200,
            "loaded {} effects; errors: {:?}",
            catalog.definitions.len(),
            catalog.errors.iter().take(8).collect::<Vec<_>>()
        );
        assert!(
            catalog.errors.is_empty(),
            "effect catalog errors: {:?}",
            catalog.errors.iter().take(20).collect::<Vec<_>>()
        );
        assert!(catalog.get("brightnesscontrast").is_some());

        let disk_catalog = EffectCatalog::load(&directory).unwrap();
        assert_eq!(catalog.definitions.len(), disk_catalog.definitions.len());
        assert_eq!(catalog.errors, disk_catalog.errors);
    }

    #[test]
    fn older_effect_instances_default_to_full_strength() {
        let effect: crate::project::Effect = serde_json::from_value(serde_json::json!({
            "id": "effect-1",
            "effect_type": "absent.brightnesscontrast",
            "enabled": true,
            "parameters": {},
            "keyframes": {}
        }))
        .unwrap();
        assert_eq!(effect.strength, 1.0);
    }
}
