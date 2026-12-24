//! CSS shorthands are editable only as whole literal slots. Each slot records all
//! longhands it controls so the UI can refuse a change that breaks another side.
use regex::Regex;
use serde::Serialize;
use std::{ops::Range, sync::LazyLock};

type Key = &'static str;
const PADDING: [Key; 4] = ["paddingTop", "paddingRight", "paddingBottom", "paddingLeft"];
const CORNERS: [Key; 4] = [
    "borderTopLeftRadius",
    "borderTopRightRadius",
    "borderBottomRightRadius",
    "borderBottomLeftRadius",
];
const TEXT: [Key; 5] = [
    "fontSize",
    "fontWeight",
    "fontFamily",
    "lineHeight",
    "letterSpacing",
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Metric {
    pub kind: Key,
    pub affects: Vec<Key>,
    slot: usize,
    numeric: bool,
    prefix: Option<String>,
    pub template: String,
}

fn kind(key: Key) -> Key {
    if CORNERS.contains(&key) {
        "radius"
    } else if TEXT.contains(&key) {
        key
    } else {
        "spacing"
    }
}

// Restrict suggestions by purpose. A 12px radius is not a 12px font token.
pub(super) fn token_kind(name: &str) -> Option<Key> {
    let name = name.to_ascii_lowercase().replace(['_', '/', ' '], "-");
    let has = |part: &str| name.split('-').any(|word| word == part);
    Some(
        if has("radius") || has("borderradius") || has("radii") || has("rounded") {
            "radius"
        } else if has("tracking") || has("letterspacing") || name.contains("letter-spacing") {
            "letterSpacing"
        } else if has("leading") || has("lineheight") || name.contains("line-height") {
            "lineHeight"
        } else if has("weight") || has("fontweight") {
            "fontWeight"
        } else if has("fontsize") || (has("font") && has("size")) || name.starts_with("--text-") {
            "fontSize"
        } else if has("font") || has("family") || has("fontfamily") {
            "fontFamily"
        } else if has("spacing") || has("space") || has("gap") || has("padding") || has("inset") {
            "spacing"
        } else {
            return None;
        },
    )
}

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^-?(?:[0-9]+\.?[0-9]*|\.[0-9]+)$").unwrap());
static VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:-?(?:\d+\.?\d*|\.\d+)(?:px|rem|em|%)?|var\(--[\w-]+\)|normal|bold)$").unwrap()
});
static WORDS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S+").unwrap());
static FAMILY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"^[\p{L}0-9 _,'"-]{1,160}$"#).unwrap());

fn groups(property: &str, count: usize) -> Option<Vec<Vec<Key>>> {
    let keys = match property {
        "padding" => PADDING,
        "borderRadius" => CORNERS,
        "gap" => {
            return match count {
                1 => Some(vec![vec!["rowGap", "columnGap"]]),
                2 => Some(vec![vec!["rowGap"], vec!["columnGap"]]),
                _ => None,
            }
        }
        _ if count == 1 => {
            let key = TEXT
                .into_iter()
                .chain(PADDING)
                .chain(CORNERS)
                .chain(["rowGap", "columnGap"])
                .find(|k| *k == property)?;
            return Some(vec![vec![key]]);
        }
        _ => return None,
    };
    let [a, b, c, d] = keys;
    Some(match count {
        1 => vec![vec![a, b, c, d]],
        2 => vec![vec![a, c], vec![b, d]],
        3 => vec![vec![a], vec![b, d], vec![c]],
        4 => vec![vec![a], vec![b], vec![c], vec![d]],
        _ => return None,
    })
}

pub(super) fn inline(property: &str, raw: &str, numeric: bool) -> Vec<(Range<usize>, Metric)> {
    if numeric && (property == "fontFamily" || !NUMBER.is_match(raw)) {
        return vec![];
    }
    let ranges = if property == "fontFamily" && FAMILY.is_match(raw) {
        vec![0..raw.len()]
    } else {
        let parts: Vec<_> = WORDS.find_iter(raw).take(5).collect();
        if parts.iter().any(|part| !VALUE.is_match(part.as_str())) {
            return vec![];
        }
        parts.iter().map(|part| part.range()).collect()
    };
    let Some(groups) = groups(property, ranges.len()) else {
        return vec![];
    };
    let template = if numeric {
        r#""var(--token)""#
    } else {
        "var(--token)"
    };
    ranges
        .into_iter()
        .zip(groups)
        .enumerate()
        .map(|(slot, (range, affects))| {
            (
                range,
                Metric {
                    kind: kind(affects[0]),
                    affects,
                    slot,
                    numeric,
                    prefix: None,
                    template: template.into(),
                },
            )
        })
        .collect()
}

static CLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"^(p[trblxy]?|gap(?:-[xy])?|rounded|leading|tracking|text|font)-([a-zA-Z0-9.]+|\[(?:length:|number:|family-name:)?(?:-?[\d.]+(?:px|em|rem)?|var\(--[\w-]+\))\])$"
).unwrap()
});

pub(super) fn utility(word: &str) -> Option<Metric> {
    let cap = CLASS.captures(word)?;
    let prefix = &cap[1];
    let value = &cap[2];
    let affects = match prefix {
        "p" => PADDING.to_vec(),
        "px" => vec![PADDING[1], PADDING[3]],
        "py" => vec![PADDING[0], PADDING[2]],
        "pt" => vec![PADDING[0]],
        "pr" => vec![PADDING[1]],
        "pb" => vec![PADDING[2]],
        "pl" => vec![PADDING[3]],
        "gap" => vec!["rowGap", "columnGap"],
        "gap-x" => vec!["columnGap"],
        "gap-y" => vec!["rowGap"],
        "rounded" => CORNERS.to_vec(),
        "leading" => vec!["lineHeight"],
        "tracking" => vec!["letterSpacing"],
        "text"
            if value.starts_with("[length:")
                || value.ends_with("px]")
                || value.ends_with("em]")
                || matches!(
                    value,
                    "xs" | "sm"
                        | "base"
                        | "lg"
                        | "xl"
                        | "2xl"
                        | "3xl"
                        | "4xl"
                        | "5xl"
                        | "6xl"
                        | "7xl"
                        | "8xl"
                        | "9xl"
                ) =>
        {
            vec!["fontSize"]
        }
        "font"
            if matches!(
                value,
                "thin"
                    | "extralight"
                    | "light"
                    | "normal"
                    | "medium"
                    | "semibold"
                    | "bold"
                    | "extrabold"
                    | "black"
            ) || value.starts_with("[number:") =>
        {
            vec!["fontWeight"]
        }
        "font"
            if matches!(value, "sans" | "serif" | "mono") || value.starts_with("[family-name:") =>
        {
            vec!["fontFamily"]
        }
        _ => return None,
    };
    let kind = kind(affects[0]);
    let hint = match kind {
        "fontSize" => "length:",
        "fontWeight" => "number:",
        "fontFamily" => "family-name:",
        _ => "",
    };
    Some(Metric {
        kind,
        affects,
        slot: 0,
        numeric: false,
        prefix: Some(prefix.into()),
        template: format!("{prefix}-[{hint}var(--token)]"),
    })
}
