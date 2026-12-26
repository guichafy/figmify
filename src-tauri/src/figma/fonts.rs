//! The database owns all file selection. Names from a design are never paths.
use fontdb::{Database, Family, Query, Style, Weight, ID};
use rustybuzz::{ttf_parser::Tag, Face, Variation};
use serde::Serialize;
use std::{
    collections::HashMap,
    sync::{Arc, OnceLock},
};

const INTER: &[u8] = include_bytes!("../../fonts/Inter.ttf");

/// Give the rasterizer the same local families and bundled fallback used to measure text.
pub(super) fn export_database() -> Database {
    let mut db = Installed::system().db.clone();
    db.load_font_data(INTER.to_vec());
    db.set_sans_serif_family("Inter");
    db
}

fn substitute(family: &str) -> Option<&'static str> {
    Some(match family.trim().to_lowercase().as_str() {
        "sf pro" | "sf pro display" | "sf pro text" | "sf pro rounded" | "sf ui text"
        | "sf ui display" | "-apple-system" | "segoe ui" | "segoe ui variable"
        | "helvetica neue" => "Inter",
        "arial" | "helvetica" => "Arimo",
        "times" | "times new roman" => "Tinos",
        "courier" | "courier new" => "Cousine",
        "calibri" => "Carlito",
        "cambria" => "Caladea",
        "menlo" | "consolas" | "sf mono" | "monaco" => "JetBrains Mono",
        "gotham" => "Montserrat",
        "futura" => "Jost",
        "pingfang" | "pingfang sc" | "microsoft yahei" | "microsoft yahei ui" | "heiti sc"
        | "simhei" | "微软雅黑" | "苹方-简" => "Noto Sans SC",
        "simsun" | "stsong" | "宋体" | "songti sc" => "Noto Serif SC",
        "pingfang tc"
        | "heiti tc"
        | "microsoft jhenghei"
        | "microsoft jhenghei ui"
        | "微軟正黑體" => "Noto Sans TC",
        "mingliu" | "pmingliu" | "songti tc" => "Noto Serif TC",
        "pingfang hk" => "Noto Sans HK",
        "hiragino"
        | "hiragino sans"
        | "hiragino kaku gothic pro"
        | "hiragino kaku gothic pron"
        | "yu gothic"
        | "yu gothic ui"
        | "meiryo"
        | "ms gothic"
        | "ms pgothic"
        | "ヒラギノ角ゴシック" => "Noto Sans JP",
        "hiragino mincho pron" | "yu mincho" | "ms mincho" => "Noto Serif JP",
        "apple sd gothic neo" | "malgun gothic" | "맑은 고딕" | "gulim" | "dotum" => {
            "Noto Sans KR"
        }
        "batang" | "applemyungjo" => "Noto Serif KR",
        _ => return None,
    })
}

struct Installed {
    db: Database,
    names: HashMap<String, String>,
}

impl Installed {
    fn new(db: Database) -> Self {
        let names = db
            .faces()
            .flat_map(|face| &face.families)
            .map(|(family, _)| (family.to_lowercase(), family.clone()))
            .collect();
        Self { db, names }
    }

    fn system() -> &'static Self {
        static INSTALLED: OnceLock<Installed> = OnceLock::new();
        INSTALLED.get_or_init(|| {
            let mut db = Database::new();
            // The macOS default search also visits /Network/Library/Fonts.
            #[cfg(target_os = "macos")]
            {
                db.load_fonts_dir("/Library/Fonts");
                db.load_fonts_dir("/System/Library/Fonts");
                if let Some(home) = dirs::home_dir() {
                    db.load_fonts_dir(home.join("Library/Fonts"));
                }
            }
            #[cfg(not(target_os = "macos"))]
            db.load_system_fonts();
            Self::new(db)
        })
    }

    fn resolve(&self, family: &str) -> Resolution {
        let key = family.trim().to_lowercase();
        let system = key == "system ui";
        let exact = self.names.get(&key);
        let selected = exact.or_else(|| {
            if system {
                [
                    "sf pro",
                    "segoe ui",
                    "helvetica neue",
                    "ubuntu",
                    "dejavu sans",
                ]
                .iter()
                .find_map(|f| self.names.get(*f))
            } else {
                let replacement = substitute(&key)?;
                self.names.get(&replacement.to_lowercase()).or_else(|| {
                    self.names.get(
                        &replacement
                            .replace("Sans ", "Sans CJK ")
                            .replace("Serif ", "Serif CJK ")
                            .to_lowercase(),
                    )
                })
            }
        });
        Resolution {
            family: family.to_owned(),
            resolved: selected.map(String::as_str).unwrap_or("Inter").to_owned(),
            missing: !system && key != "inter" && exact.is_none(),
            bundled: selected.is_none(),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub(super) struct Resolution {
    family: String,
    pub resolved: String,
    pub missing: bool,
    bundled: bool,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub(super) struct Font {
    pub family: String,
    pub weight: u32,
    pub italic: bool,
}

struct Data {
    bytes: Arc<[u8]>,
    index: u32,
}

/// One batch shares the bytes even if a variable font supplies many weights.
#[derive(Default)]
pub(super) struct Fonts {
    sources: HashMap<Font, Option<ID>>,
    data: HashMap<ID, Data>,
    bytes: usize,
}

impl Fonts {
    pub fn resolve(&self, family: &str) -> Resolution {
        Installed::system().resolve(family)
    }

    pub fn face(&mut self, font: &Font) -> Face<'_> {
        let db = Installed::system();
        let id = *self.sources.entry(font.clone()).or_insert_with(|| {
            let choice = db.resolve(&font.family);
            if choice.bundled {
                return None;
            }
            let id = db.db.query(&Query {
                families: &[Family::Name(&choice.resolved)],
                weight: Weight(font.weight.clamp(1, 1000) as u16),
                style: if font.italic {
                    Style::Italic
                } else {
                    Style::Normal
                },
                ..Default::default()
            })?;
            if !self.data.contains_key(&id) {
                let data = db.db.with_face_data(id, |bytes, index| {
                    Face::from_slice(bytes, index)?;
                    Some(Data {
                        bytes: Arc::from(bytes),
                        index,
                    })
                })??;
                self.bytes += data.bytes.len();
                self.data.insert(id, data);
            }
            Some(id)
        });
        let mut face = id
            .and_then(|id| self.data.get(&id))
            .and_then(|data| Face::from_slice(&data.bytes, data.index))
            .unwrap_or_else(|| Face::from_slice(INTER, 0).expect("bundled Inter font"));
        face.set_variations(&[
            Variation {
                tag: Tag::from_bytes(b"wght"),
                value: font.weight as f32,
            },
            Variation {
                tag: Tag::from_bytes(b"slnt"),
                value: if font.italic { -10. } else { 0. },
            },
            Variation {
                tag: Tag::from_bytes(b"ital"),
                value: if font.italic { 1. } else { 0. },
            },
        ]);
        face
    }

    pub fn trim(&mut self) {
        if self.bytes > 64 * 1024 * 1024 {
            *self = Self::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equivalent_families_are_deterministic_and_only_local() {
        let mut local = Installed::new(Database::new());
        for (name, target) in [
            ("SF Pro Text", "Inter"),
            ("Segoe UI", "Inter"),
            ("Helvetica Neue", "Inter"),
            ("Arial", "Arimo"),
            ("TIMES NEW ROMAN", "Tinos"),
            ("Courier New", "Cousine"),
            ("Calibri", "Carlito"),
            ("Menlo", "JetBrains Mono"),
            ("Consolas", "JetBrains Mono"),
            ("SF Mono", "JetBrains Mono"),
            ("Gotham", "Montserrat"),
            ("Futura", "Jost"),
            ("PingFang SC", "Noto Sans SC"),
            ("PingFang TC", "Noto Sans TC"),
            ("Hiragino Sans", "Noto Sans JP"),
            ("Microsoft YaHei", "Noto Sans SC"),
            ("Malgun Gothic", "Noto Sans KR"),
        ] {
            assert_eq!(substitute(name), Some(target));
            local.names.insert(target.to_lowercase(), target.into());
            let resolved = local.resolve(name);
            assert!(resolved.missing && !resolved.bundled);
            assert_eq!(resolved.resolved, target);
        }
        let unknown = local.resolve("Missing Display");
        assert!(unknown.missing && unknown.bundled);
        assert_eq!(unknown.resolved, "Inter");
        local.names.insert("arial".into(), "Arial".into());
        assert!(!local.resolve(" arial ").missing);
        assert_eq!(local.resolve("Arial").resolved, "Arial");
    }

    #[test]
    fn system_face_is_read_with_the_correct_collection_index() {
        let db = Installed::system();
        // A minimal headless image can legitimately have no fonts installed.
        let Some(first) = db.db.faces().find(|f| !f.families.is_empty()) else {
            return;
        };
        let mut fonts = Fonts::default();
        let font = Font {
            family: first.families[0].0.clone(),
            weight: 400,
            italic: false,
        };
        assert!(!fonts.resolve(&font.family).bundled);
        assert!(fonts.face(&font).units_per_em() > 0);
        assert!(fonts.sources[&font].is_some());
    }
}
