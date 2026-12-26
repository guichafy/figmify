//! Grid lines use persistent GUIDs. Cell anchors must survive a track resize.
use super::{
    compat::{get_figmify_plugin_data, set_figmify_plugin_data},
    roundtrip::{fractional_position, guid_value_to_string as key, parse_guid_to_value as guid},
};
use crate::error::{AppError, AppResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

pub const LIMIT: usize = 128;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum Kind {
    Fixed,
    Flex,
    Hug,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Track {
    pub id: String,
    pub kind: Kind,
    pub value: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Grid {
    pub columns: Vec<Track>,
    pub rows: Vec<Track>,
    pub column_gap: f64,
    pub row_gap: f64,
    pub column_anchor: Option<String>,
    pub row_anchor: Option<String>,
    pub column_span: u16,
    pub row_span: u16,
}

impl Default for Grid {
    fn default() -> Self {
        Self {
            columns: vec![],
            rows: vec![],
            column_gap: 0.,
            row_gap: 0.,
            column_anchor: None,
            row_anchor: None,
            column_span: 1,
            row_span: 1,
        }
    }
}

impl Grid {
    pub fn validate(&self) -> AppResult<()> {
        let valid_id = |id: &String| {
            id.split_once(':').is_some_and(|(s, l)| {
                s.parse::<u32>().is_ok()
                    && l.parse::<u32>().is_ok()
                    && key(&guid(id)).as_ref() == Some(id)
            })
        };
        let mut ids = HashSet::new();
        if self.columns.len() > LIMIT
            || self.rows.len() > LIMIT
            || [self.column_gap, self.row_gap]
                .iter()
                .any(|n| !(0.0..=100000.).contains(n))
            || [self.column_span, self.row_span]
                .iter()
                .any(|n| !(1..=LIMIT as u16).contains(n))
            || self
                .column_anchor
                .iter()
                .chain(&self.row_anchor)
                .any(|id| !valid_id(id))
            || self.columns.iter().chain(&self.rows).any(|t| {
                !valid_id(&t.id)
                    || !ids.insert(&t.id)
                    || !(0.0..=100000.).contains(&t.value)
                    || t.kind == Kind::Flex && t.value == 0.
            })
        {
            return Err(AppError::InvalidInput(
                "Configuração de grade inválida. Confira as medidas, as linhas e as colunas."
                    .into(),
            ));
        }
        Ok(())
    }
}

fn tracks(positions: &Value, sizing: &Value) -> Vec<Track> {
    let sizes: HashMap<_, _> = sizing["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| Some((key(&v["id"])?, &v["trackSize"])))
        .collect();
    let mut lines: Vec<_> = positions["entries"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    lines.sort_by_key(|v| v["position"].as_str());
    lines
        .into_iter()
        .filter_map(|v| {
            let id = key(&v["id"])?;
            let size = sizes
                .get(&id)
                .map(|s| s.get("maxSizing").unwrap_or(&s["minSizing"]))
                .unwrap_or(&Value::Null);
            let kind = match size["type"].as_str() {
                Some("FIXED") => Kind::Fixed,
                Some("HUG") => Kind::Hug,
                _ => Kind::Flex,
            };
            let value = size["value"].as_f64().unwrap_or(1.);
            Some(Track {
                id,
                value: if kind == Kind::Flex && value <= 0. {
                    1.
                } else {
                    value
                },
                kind,
            })
        })
        .collect()
}

pub fn read(nc: &Value) -> Option<Box<Grid>> {
    if let Some(raw) = get_figmify_plugin_data(nc, "grid") {
        if let Ok(grid) = serde_json::from_str::<Grid>(raw) {
            if grid.validate().is_ok() {
                return Some(Box::new(grid));
            }
        }
    }
    if nc["stackMode"] != "GRID"
        && ![
            "gridRowSpan",
            "gridColumnSpan",
            "gridRowAnchor",
            "gridColumnAnchor",
        ]
        .iter()
        .any(|k| nc.get(k).is_some())
    {
        return None;
    }
    let span = |k: &str| nc[k].as_u64().unwrap_or(1).clamp(1, LIMIT as u64) as u16;
    let anchor =
        |v: &Value| key(v).filter(|_| v["sessionID"] != u32::MAX || v["localID"] != u32::MAX);
    Some(Box::new(Grid {
        columns: tracks(&nc["gridColumns"], &nc["gridColumnsSizing"]),
        rows: tracks(&nc["gridRows"], &nc["gridRowsSizing"]),
        column_gap: nc["gridColumnGap"].as_f64().unwrap_or(0.),
        row_gap: nc["gridRowGap"].as_f64().unwrap_or(0.),
        column_anchor: anchor(&nc["gridColumnAnchor"]),
        row_anchor: anchor(&nc["gridRowAnchor"]),
        column_span: span("gridColumnSpan"),
        row_span: span("gridRowSpan"),
    }))
}

fn write_axis(obj: &mut Map<String, Value>, axis: &str, lines: &[Track], base: Option<&[Track]>) {
    let sizing = format!("{axis}Sizing");
    let old = obj.get(axis).unwrap_or(&Value::Null);
    let old_sizes = obj.get(&sizing).unwrap_or(&Value::Null);
    let previous = tracks(old, old_sizes);
    // An empty axis still needs an explicit map to replace tracks from the component.
    let clearing = lines.is_empty() && old.is_null() && base.is_some_and(|b| !b.is_empty());
    if previous == lines && !clearing {
        return;
    }
    if base == Some(lines) {
        obj.remove(axis);
        obj.remove(&sizing);
        return;
    }
    let same_order = lines
        .iter()
        .map(|t| &t.id)
        .eq(previous.iter().map(|t| &t.id));
    let entries = lines
        .iter()
        .map(|t| {
            let id = guid(&t.id);
            if previous.contains(t) {
                if let Some(v) = old_sizes["entries"]
                    .as_array()
                    .and_then(|a| a.iter().find(|v| v["id"] == id))
                {
                    return v.clone();
                }
            }
            let max = json!({"type":t.kind, "value":t.value});
            let min = if t.kind == Kind::Flex {
                json!({"type":"FIXED","value":0})
            } else {
                max.clone()
            };
            json!({"id":id,"trackSize":{"minSizing":min,"maxSizing":max}})
        })
        .collect::<Vec<_>>();
    obj.insert(sizing, json!({"entries":entries}));
    if !same_order || clearing {
        let positions = lines
            .iter()
            .enumerate()
            .map(|(i, t)| json!({"id":guid(&t.id),"position":fractional_position(i)}))
            .collect::<Vec<_>>();
        obj.insert(axis.into(), json!({"entries":positions}));
    }
}

pub fn write(obj: &mut Map<String, Value>, grid: Option<&Grid>, container: bool, native: bool) {
    if let Some(g) = grid {
        write_with_base(obj, g, container, native, None);
    }
}

/// In an instance, an omitted field takes the value of the component.
pub(super) fn write_with_base(
    obj: &mut Map<String, Value>,
    g: &Grid,
    container: bool,
    native: bool,
    base: Option<&Grid>,
) {
    if !native {
        set_figmify_plugin_data(obj, "grid", &json!(g).to_string());
        set_figmify_plugin_data(
            obj,
            "gridContainer",
            if container { "true" } else { "false" },
        );
        return;
    }
    if container {
        write_axis(
            obj,
            "gridColumns",
            &g.columns,
            base.map(|b| b.columns.as_slice()),
        );
        write_axis(obj, "gridRows", &g.rows, base.map(|b| b.rows.as_slice()));
        for (key, value, inherited) in [
            ("gridColumnGap", g.column_gap, base.map(|b| b.column_gap)),
            ("gridRowGap", g.row_gap, base.map(|b| b.row_gap)),
        ] {
            if inherited != Some(value) {
                obj.insert(key.into(), json!(value));
            } else if obj.get(key).and_then(Value::as_f64) != Some(value) {
                obj.remove(key);
            }
        }
    } else {
        for k in [
            "gridColumns",
            "gridRows",
            "gridColumnsSizing",
            "gridRowsSizing",
            "gridColumnGap",
            "gridRowGap",
        ] {
            obj.remove(k);
        }
    }
    for (name, anchor, span, old_anchor, old_span) in [
        (
            "Column",
            &g.column_anchor,
            g.column_span,
            base.and_then(|b| b.column_anchor.as_ref()),
            base.map_or(1, |b| b.column_span),
        ),
        (
            "Row",
            &g.row_anchor,
            g.row_span,
            base.and_then(|b| b.row_anchor.as_ref()),
            base.map_or(1, |b| b.row_span),
        ),
    ] {
        let k = format!("grid{name}Anchor");
        if anchor.as_ref() != old_anchor {
            // An invalid GUID explicitly switches an inherited anchor back to automatic.
            let value = anchor
                .as_deref()
                .map(guid)
                .unwrap_or_else(|| json!({"sessionID":u32::MAX,"localID":u32::MAX}));
            obj.insert(k, value);
        } else if obj.get(&k).and_then(key).as_ref() != old_anchor {
            obj.remove(&k);
        }
        let k = format!("grid{name}Span");
        if span != old_span {
            obj.insert(k, json!(span));
        } else if obj.get(&k).and_then(Value::as_u64) != Some(u64::from(span)) {
            obj.remove(&k);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::editor::{create_blank_document, layout::recompute_document_layouts};
    use crate::figma::{
        parser::{parse_fig_bytes_with_archive, AutoLayout, DocumentRole},
        roundtrip::serialize_document_to_fig_bytes,
    };

    #[test]
    fn grid_geometry_and_native_anchors_survive_archive_edits() {
        let mut doc = create_blank_document("Grid".into(), DocumentRole::Screen, None);
        let frame = &mut doc.pages[0].children[0];
        let mut first = frame.clone();
        first.id = "1:11".into();
        first.height = 33.;
        first.width = 30.;
        let mut second = first.clone();
        second.id = "1:12".into();
        second.live_control = Some(true);
        second.grid = Some(Box::new(Grid {
            column_anchor: Some("2:2".into()),
            row_anchor: Some("2:5".into()),
            column_span: 2,
            ..Grid::default()
        }));
        frame.auto_layout = Some(AutoLayout {
            mode: "GRID".into(),
            spacing: 0.,
            padding_top: 0.,
            padding_left: 0.,
            padding_right: 0.,
            padding_bottom: 0.,
            primary_align: "MIN".into(),
            counter_align: "MIN".into(),
            primary_sizing: "FIXED".into(),
            counter_sizing: "FIXED".into(),
            wrap: false,
        });
        let track = |n, kind, value| Track {
            id: format!("2:{n}"),
            kind,
            value,
        };
        frame.grid = Some(Box::new(Grid {
            columns: vec![
                track(1, Kind::Fixed, 80.),
                track(2, Kind::Flex, 1.),
                track(3, Kind::Flex, 2.),
            ],
            rows: vec![track(4, Kind::Hug, 1.), track(5, Kind::Fixed, 60.)],
            column_gap: 10.,
            row_gap: 7.,
            ..Grid::default()
        }));
        frame.width = 400.;
        frame.children = vec![first, second];
        let original = frame.grid.clone();
        let mut copy = frame.clone();
        crate::editor::ops::reassign_guids_recursive_pub(&mut copy, &mut 100);
        let copied_track = &copy.grid.as_ref().unwrap().columns[1].id;
        assert_ne!(copied_track, "2:2");
        assert_eq!(
            copy.children[1]
                .grid
                .as_ref()
                .unwrap()
                .column_anchor
                .as_ref(),
            Some(copied_track)
        );
        recompute_document_layouts(&mut doc);
        let children = &doc.pages[0].children[0].children;
        assert_eq!(children[0].width, 80.);
        let b = &children[1];
        assert_eq!((b.x, b.y, b.width, b.height), (90., 40., 310., 60.));
        let save = |doc, archive| {
            serialize_document_to_fig_bytes(
                doc,
                archive,
                &HashSet::from(["1:10".into()]),
                &HashSet::new(),
            )
            .unwrap()
        };
        let load = |bytes: &[u8]| {
            parse_fig_bytes_with_archive(bytes, None, "Grid".into(), DocumentRole::Screen).unwrap()
        };
        let (mut parsed, archive) = load(&save(&doc, None));
        let frame = &mut parsed.pages[0].children[0];
        assert_eq!(frame.auto_layout.as_ref().unwrap().mode, "GRID");
        assert_eq!(frame.grid, original);
        assert_eq!(frame.children[1].live_control, Some(true));
        assert_eq!(frame.children[1].grid, b.grid);
        frame.grid.as_mut().unwrap().columns[0].value = 120.;
        recompute_document_layouts(&mut parsed);
        let (again, _) = load(&save(&parsed, Some(&archive)));
        let b = &again.pages[0].children[0].children[1];
        assert_eq!((b.x, b.y, b.width, b.height), (130., 40., 270., 60.));
        assert_eq!(
            b.grid.as_ref().unwrap().column_anchor.as_deref(),
            Some("2:2")
        );
    }

    #[test]
    fn grid_rejects_invalid_placement_and_duplicate_ids() {
        let mut grid = Grid {
            row_span: 0,
            ..Grid::default()
        };
        assert!(grid.validate().is_err());
        grid.row_span = 1;
        grid.columns = vec![
            Track {
                id: "1:42".into(),
                kind: Kind::Flex,
                value: 1.
            };
            2
        ];
        assert!(grid.validate().is_err());
    }
}
