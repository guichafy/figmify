//! Mode-local dependencies are evaluated on the complete batch, before refreshing bound layers.
use super::modes::VariableEnv;
use super::ops::parse_hex_color;
use crate::error::{AppError, AppResult};
use crate::figma::parser::{ParsedFigDocument, RawFigmaVariable, RgbaColor};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub enum ColorFormula {
    Alpha {
        base: String,
        percent: f64,
    },
    Mix {
        base: String,
        other: String,
        percent: f64,
    },
    Alias {
        base: String,
    },
}

fn invalid() -> AppError {
    AppError::InvalidInput(
        "Use cores existentes na mesma coleção e uma porcentagem de 0 a 100.".into(),
    )
}

pub(super) fn assign(var: &mut RawFigmaVariable, mode: String, value: Value) -> AppResult<()> {
    if let Some(raw) = value.get("formula") {
        if var.value_type != "COLOR" {
            return Err(invalid());
        }
        let formula = serde_json::from_value(raw.clone()).map_err(|_| invalid())?;
        var.color_formulas.insert(mode, formula);
    } else {
        var.color_formulas.remove(&mode);
        var.mode_values.insert(mode, value);
    }
    Ok(())
}

struct Evaluation<'a> {
    env: VariableEnv<'a>,
    vars: HashMap<&'a str, &'a RawFigmaVariable>,
    cache: HashMap<(&'a str, &'a str), RgbaColor>,
    visiting: HashSet<(&'a str, &'a str)>,
}

impl<'a> Evaluation<'a> {
    fn resolve(&mut self, id: &'a str, mode: &'a str, collection: &str) -> AppResult<RgbaColor> {
        let var = *self.vars.get(id).ok_or_else(invalid)?;
        if var.value_type != "COLOR" || var.collection_id != collection {
            return Err(invalid());
        }
        let key = (id, mode);
        if let Some(color) = self.cache.get(&key) {
            return Ok(color.clone());
        }
        if self.visiting.len() >= 64 || !self.visiting.insert(key) {
            return Err(AppError::InvalidInput(
                "Referência circular ou cadeia de cores longa demais.".into(),
            ));
        }
        let fraction = |n: f64| {
            (0.0..=100.0)
                .contains(&n)
                .then_some(n / 100.0)
                .ok_or_else(invalid)
        };
        let color = match var.color_formulas.get(mode) {
            Some(ColorFormula::Alpha { base, percent }) => RgbaColor {
                a: fraction(*percent)?,
                ..self.resolve(base, mode, collection)?
            },
            Some(ColorFormula::Mix {
                base,
                other,
                percent,
            }) => {
                let a = self.resolve(base, mode, collection)?;
                let b = self.resolve(other, mode, collection)?;
                let t = fraction(*percent)?;
                let mix = |x: f64, y: f64| x * (1.0 - t) + y * t;
                RgbaColor {
                    r: mix(a.r, b.r),
                    g: mix(a.g, b.g),
                    b: mix(a.b, b.b),
                    a: mix(a.a, b.a),
                }
            }
            Some(ColorFormula::Alias { base }) => self.resolve(base, mode, collection)?,
            // A native alias may leave this collection. Cache the default color here,
            // leaving the alias intact for per-frame resolution by VariableEnv.
            None => self.env
                .resolve_value(id, &HashMap::from([(collection.to_owned(), mode.to_owned())]), None)
                .and_then(|value| parse_hex_color(value.as_str()?))
                .ok_or_else(invalid)?,
        };
        self.visiting.remove(&key);
        self.cache.insert(key, color.clone());
        Ok(color)
    }
}

pub(super) fn recompute(doc: &mut ParsedFigDocument, mutated: &mut Vec<String>) -> AppResult<()> {
    if !doc.variables.iter().any(|v| !v.color_formulas.is_empty()) {
        return Ok(());
    }
    let mut state = Evaluation {
        env: VariableEnv::from_documents(std::slice::from_ref(doc)),
        vars: doc.variables.iter().map(|v| (v.id.as_str(), v)).collect(),
        cache: HashMap::new(),
        visiting: HashSet::new(),
    };
    let mut results = Vec::new();
    for (i, var) in doc.variables.iter().enumerate() {
        for (mode, formula) in &var.color_formulas {
            let col = doc
                .variable_collections
                .iter()
                .find(|c| c.id == var.collection_id)
                .ok_or_else(invalid)?;
            if !col.modes.iter().any(|m| m.mode_id == *mode) && mode != "default" {
                return Err(invalid());
            }
            let color = state.resolve(&var.id, mode, &col.id)?;
            let alias = match formula {
                ColorFormula::Alias { base } => Some(state.vars[base.as_str()].name.clone()),
                _ => None,
            };
            results.push((
                i,
                mode.clone(),
                Value::String(color.to_hex()),
                mode == &col.default_mode_id || mode == "default",
                alias,
            ));
        }
    }
    for (i, mode, value, primary, alias) in results {
        let var = &mut doc.variables[i];
        if var.mode_values.get(&mode) != Some(&value) && !mutated.contains(&var.id) {
            mutated.push(var.id.clone());
        }
        if primary {
            var.value = value.clone();
            var.alias_target = alias;
        }
        var.mode_values.insert(mode, value);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{
        create_blank_document, execute_transaction, history::EditorHistoryStore, undo_document,
        TransactionRequest,
    };
    use crate::figma::{
        parser::{parse_fig_bytes_with_archive, DocumentRole},
        roundtrip::serialize_document_to_fig_bytes,
        shadcn_kit::variables::build_collections_and_variables,
    };
    use serde_json::json;

    #[test]
    fn formulas_recalculate_per_mode_roundtrip_and_reject_cycles_atomically() {
        let mut doc = create_blank_document("Colors.fig".into(), DocumentRole::DesignSystem, None);
        (doc.variable_collections, doc.variables) = build_collections_and_variables(&doc.id);
        let mut history = EditorHistoryStore::default();
        let id = doc.id.clone();
        let ids: Vec<_> = doc.variables.iter().take(4).map(|v| v.id.clone()).collect();
        let names: Vec<_> = doc
            .variables
            .iter()
            .take(4)
            .map(|v| v.name.clone())
            .collect();
        let update = |i: usize, v: Value| json!({"collectionName":"Theme","variableName":names[i],"valueType":"COLOR","modeValues":{"Light":v}});
        let request = |updates: Vec<Value>| {
            serde_json::from_value::<TransactionRequest>(json!({
            "docId":id,"label":"Edit","ops":[{"op":"update_document_variables","createMissing":false,"updates":updates}]
        })).unwrap()
        };
        let original_dark = doc.variables[2].mode_values["10:12"].clone();
        execute_transaction(
            &mut doc,
            &mut history,
            &request(vec![
                update(
                    2,
                    json!({"formula":{"kind":"alpha","base":ids[3],"percent":50}}),
                ),
                update(
                    3,
                    json!({"formula":{"kind":"mix","base":ids[0],"other":ids[1],"percent":25}}),
                ),
                update(0, json!("#000000")),
                update(1, json!("#FFFFFF")),
            ]),
        )
        .unwrap();
        assert_eq!(doc.variables[2].mode_values["10:11"], "#40404080");
        assert_eq!(doc.variables[2].mode_values["10:12"], original_dark);
        let previous = doc.variables.clone();
        let cycle = request(vec![update(
            0,
            json!({"formula":{"kind":"alias","base":ids[2]}}),
        )]);
        assert!(execute_transaction(&mut doc, &mut history, &cycle).is_err());
        assert_eq!(doc.variables, previous);
        execute_transaction(
            &mut doc,
            &mut history,
            &request(vec![update(0, json!("#FFFFFF"))]),
        )
        .unwrap();
        assert_eq!(doc.variables[2].mode_values["10:11"], "#FFFFFF80");
        undo_document(&mut doc, &mut history).unwrap();
        assert_eq!(doc.variables, previous);
        let bytes =
            serialize_document_to_fig_bytes(&doc, None, &HashSet::new(), &HashSet::new()).unwrap();
        let (mut parsed, archive) = parse_fig_bytes_with_archive(
            &bytes,
            None,
            "Colors.fig".into(),
            DocumentRole::DesignSystem,
        )
        .unwrap();
        let derived = parsed.variables.iter().find(|v| v.id == ids[2]).unwrap();
        assert_eq!(derived.mode_values["10:11"], "#40404080");
        assert_eq!(derived.color_formulas, previous[2].color_formulas);
        let mut req = request(vec![update(2, json!("#123456"))]);
        req.doc_id = parsed.id.clone();
        let result = execute_transaction(&mut parsed, &mut history, &req).unwrap();
        let changed = result.outcome.mutated_node_ids.into_iter().collect();
        let bytes =
            serialize_document_to_fig_bytes(&parsed, Some(&archive), &changed, &HashSet::new())
                .unwrap();
        let (parsed, _) = parse_fig_bytes_with_archive(
            &bytes,
            None,
            "Colors.fig".into(),
            DocumentRole::DesignSystem,
        )
        .unwrap();
        assert!(parsed
            .variables
            .iter()
            .find(|v| v.id == ids[2])
            .unwrap()
            .color_formulas
            .is_empty());
    }

    #[test]
    fn calculated_colors_follow_named_modes_when_kiwi_assigns_guids() {
        let mut doc = create_blank_document("Named.fig".into(), DocumentRole::DesignSystem, None);
        (doc.variable_collections, doc.variables) = build_collections_and_variables(&doc.id);
        let theme = &mut doc.variable_collections[0];
        let mode = theme
            .modes
            .iter_mut()
            .find(|m| m.mode_id == "10:11")
            .unwrap();
        mode.mode_id = "light".into();
        theme.default_mode_id = "light".into();
        for variable in &mut doc.variables {
            if let Some(color) = variable.mode_values.remove("10:11") {
                variable.mode_values.insert("light".into(), color);
            }
        }
        let base = doc.variables[0].id.clone();
        let target = doc.variables[1].id.clone();
        assign(
            &mut doc.variables[1],
            "light".into(),
            json!({"formula":{"kind":"alpha","base":base,"percent":50}}),
        )
        .unwrap();
        recompute(&mut doc, &mut vec![]).unwrap();
        let bytes =
            serialize_document_to_fig_bytes(&doc, None, &HashSet::new(), &HashSet::new()).unwrap();
        let (mut parsed, _) = parse_fig_bytes_with_archive(
            &bytes,
            None,
            "Named.fig".into(),
            DocumentRole::DesignSystem,
        )
        .unwrap();
        let mode_id = parsed
            .variable_collections
            .iter()
            .find(|c| c.name == "Theme")
            .unwrap()
            .modes
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case("light"))
            .unwrap()
            .mode_id
            .clone();
        let color = parsed.variables.iter_mut().find(|v| v.id == base).unwrap();
        assign(color, mode_id.clone(), json!("#102030")).unwrap();
        recompute(&mut parsed, &mut vec![]).unwrap();
        let after = parsed.variables.iter().find(|v| v.id == target).unwrap();
        assert_eq!(after.mode_values[&mode_id], "#10203080");
    }
}
