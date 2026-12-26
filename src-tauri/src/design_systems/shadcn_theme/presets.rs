//! Create codes are versioned base62 bit fields. The public shadcn/preset
//! tables in presets.json are pinned with the CLI, never fetched on import.
use super::*;
use std::sync::LazyLock;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Catalog {
    source_version: String,
    official: Vec<OfficialPreset>,
    styles: Vec<String>,
    base_colors: Vec<String>,
    colors: Vec<String>,
    icons: Vec<String>,
    fonts: Vec<String>,
    radii: Vec<String>,
    menu_colors: Vec<String>,
    menu_accents: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub(super) struct OfficialPreset {
    pub id: String,
    pub name: String,
    pub source: String,
    pub code: String,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    serde_json::from_str(include_str!("presets.json")).expect("invalid embedded Create catalog")
});

pub(super) fn official() -> &'static [OfficialPreset] {
    &CATALOG.official
}

fn unsupported() -> AppError {
    AppError::InvalidInput(
        "Código de preset inválido ou de versão incompatível. Importe CSS ou parâmetros explícitos do Create.".into(),
    )
}

#[derive(Default)]
pub(super) struct Parameters {
    pub code: Option<String>,
    pub fields: ThemeImportResult,
    pub menu_color: Option<String>,
    pub menu_accent: Option<String>,
    pub chart_color: Option<String>,
    pub font_heading: Option<String>,
}

pub(super) fn decode_preset(code: &str) -> AppResult<ThemeImportResult> {
    resolve(Parameters {
        code: Some(code.into()),
        ..Default::default()
    })
}

fn fill_from_code(code: &str, params: &mut Parameters) -> AppResult<()> {
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let [version @ (b'a' | b'b'), digits @ ..] = code.as_bytes() else {
        return Err(unsupported());
    };
    if !(1..=9).contains(&digits.len()) {
        return Err(unsupported());
    }
    let mut bits = 0u64;
    for digit in digits {
        let index = ALPHABET
            .iter()
            .position(|c| c == digit)
            .ok_or_else(unsupported)?;
        bits = bits * 62 + index as u64;
    }
    // Accept the ranges actually produced by the encoder. Reserved indices
    // and unknown high bits must not silently turn into the package defaults.
    let mut take = |width: u32| {
        let index = (bits & ((1u64 << width) - 1)) as usize;
        bits >>= width;
        index
    };
    let catalog = &*CATALOG;
    let field = |values: &'static [String], index: usize| {
        values
            .get(index)
            .map(String::as_str)
            .ok_or_else(unsupported)
    };
    // Read every index even for overridden values to reject malformed codes.
    let mut fill =
        |target: &mut Option<String>, values: &'static [String], width| -> AppResult<()> {
            let value = field(values, take(width))?;
            target.get_or_insert_with(|| value.into());
            Ok(())
        };
    let out = &mut params.fields;
    out.source_version = Some(catalog.source_version.clone());
    fill(&mut params.menu_color, &catalog.menu_colors, 3)?;
    fill(&mut params.menu_accent, &catalog.menu_accents, 3)?;
    fill(&mut out.radius, &catalog.radii, 4)?;
    fill(&mut out.font, &catalog.fonts, 6)?;
    fill(&mut out.icon_library, &catalog.icons, 6)?;
    fill(&mut out.accent_theme, &catalog.colors, 6)?;
    fill(&mut out.base_color, &catalog.base_colors, 6)?;
    fill(&mut out.style, &catalog.styles, 6)?;
    if *version == b'b' {
        fill(&mut params.chart_color, &catalog.colors, 6)?;
        if let Some(index) = take(5).checked_sub(1) {
            let heading = field(&catalog.fonts, index)?;
            params.font_heading.get_or_insert_with(|| heading.into());
        }
    }
    if bits != 0 {
        return Err(unsupported());
    }
    Ok(())
}

// Never echo arbitrary pasted values. Only names from the embedded tables are public.
fn diagnostic(label: &str, value: &str, allowed: &[String]) -> String {
    match allowed.iter().find(|item| item.eq_ignore_ascii_case(value)) {
        Some(name) => format!("{label} ({name})"),
        None => label.into(),
    }
}

pub(super) fn resolve(mut params: Parameters) -> AppResult<ThemeImportResult> {
    if let Some(code) = params.code.take() {
        fill_from_code(&code, &mut params)?;
    }
    let mut result = params.fields;
    for (key, value, allowed) in [
        ("menuColor", params.menu_color, &CATALOG.menu_colors),
        ("menuAccent", params.menu_accent, &CATALOG.menu_accents),
        ("chartColor", params.chart_color, &CATALOG.colors),
    ] {
        if let Some(value) = value {
            result.ignored.push(diagnostic(key, &value, allowed));
        }
    }
    if let Some(heading) = params
        .font_heading
        .filter(|s| !s.eq_ignore_ascii_case("inherit"))
    {
        result
            .incompatible
            .push(diagnostic("fontHeading", &heading, &CATALOG.fonts));
    }
    let mut normalize = |field: &mut Option<String>,
                         label: &str,
                         allowed: &[String],
                         validate: fn(&str) -> Option<String>| {
        if let Some(value) = field.take() {
            *field = validate(&value.to_ascii_lowercase());
            if field.is_none() {
                result.incompatible.push(diagnostic(label, &value, allowed));
            }
        }
    };
    normalize(&mut result.style, "Estilo", &[], |s| {
        if s.is_empty() {
            return None;
        }
        canonical_style(Some(s))
            .ok()
            .map(|s| s.to_ascii_lowercase())
    });
    normalize(
        &mut result.base_color,
        "Cor base",
        &CATALOG.base_colors,
        |s| (s == "zinc" || !base_color_overrides(s).is_empty()).then(|| s.into()),
    );
    if let (Some(theme), Some(base)) = (&result.accent_theme, &result.base_color) {
        if theme.eq_ignore_ascii_case(base) {
            result.accent_theme = Some("default".into());
        }
    }
    normalize(&mut result.accent_theme, "Destaque", &CATALOG.colors, |s| {
        (s == "default" || !accent_theme_overrides(s).is_empty()).then(|| s.into())
    });
    normalize(&mut result.icon_library, "Ícones", &[], |s| {
        canonical_icon_library(Some(s)).ok().flatten()
    });
    normalize(&mut result.font, "Fonte", &CATALOG.fonts, |s| match s {
        "inter" => Some("Inter".into()),
        "jetbrains mono" | "jetbrains-mono" => Some("JetBrains Mono".into()),
        _ => None,
    });
    if result
        .radius
        .as_deref()
        .is_some_and(|s| s.eq_ignore_ascii_case("default"))
    {
        result.radius = None;
        result.radius_source = Some(RadiusSource::Style);
    }
    normalize(&mut result.radius, "Raio", &CATALOG.radii, |s| {
        if s == "none" {
            return Some("0rem".into());
        }
        parse_radius_px(s).map(|(value, _)| value)
    });
    normalize(&mut result.base, "Base de componentes", &[], |s| {
        canonical_base(Some(s)).ok().flatten()
    });
    // A base on its own is informational and never replaces the local primitives.
    if result.style.is_none()
        && result.base_color.is_none()
        && result.accent_theme.is_none()
        && result.icon_library.is_none()
        && result.font.is_none()
        && result.radius_source.is_none()
        && result.radius.is_none()
    {
        return Err(import::no_values());
    }
    Ok(result)
}
