//! Reads the CSS colors that a profile may have and compares them like WCAG does.
use regex::Regex;
use std::sync::LazyLock;

/// Linear light sRGB, from 0 to 1, and opacity.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Color {
    rgb: [f64; 3],
    alpha: f64,
}

impl Color {
    /// Hexadecimal with 3, 4, 6 or 8 digits, `rgb()`, `hsl()` and `oklch()`. An accepted value is safe
    /// to write in a stylesheet: it cannot end a declaration or a comment.
    pub(crate) fn parse(value: &str) -> Option<Self> {
        if !is_plain(value) {
            return None;
        }
        if let Some(digits) = value.strip_prefix('#') {
            return Self::from_hex(digits);
        }
        let (function, rest) = value.split_once('(')?;
        let arguments = rest.strip_suffix(')')?;
        let [a, b, c, alpha] = numbers(arguments)?;
        // The syntax with commas is older and accepts less.
        let valid = !arguments.contains(',')
            || match function {
                "rgb" | "rgba" => a.percent == b.percent && b.percent == c.percent,
                "hsl" | "hsla" => b.percent && c.percent,
                _ => false,
            };
        if !valid {
            return None;
        }
        let rgb = match function {
            "rgb" | "rgba" => [a, b, c].map(|n| linear((n.of(255.0) / 255.0).clamp(0.0, 1.0))),
            "hsl" | "hsla" if !a.percent => {
                from_hsl(a.value, b.of(100.0) / 100.0, c.of(100.0) / 100.0)
            }
            "oklch" if !c.percent => {
                let (chroma, hue) = (b.of(0.4).max(0.0), c.value.to_radians());
                let lab = [
                    a.of(1.0).clamp(0.0, 1.0),
                    chroma * hue.cos(),
                    chroma * hue.sin(),
                ];
                from_oklab(lab)
            }
            _ => return None,
        };
        let alpha = alpha.of(1.0).clamp(0.0, 1.0);
        // Huge numbers overflow.
        rgb.iter()
            .all(|channel| channel.is_finite())
            .then_some(Self { rgb, alpha })
    }

    fn from_hex(digits: &str) -> Option<Self> {
        let digits: Option<Vec<u32>> = digits.chars().map(|c| c.to_digit(16)).collect();
        let digits = digits?;
        let bytes: Vec<u32> = match digits.len() {
            3 | 4 => digits.iter().map(|digit| digit * 17).collect(),
            6 | 8 => digits
                .chunks(2)
                .map(|pair| pair[0] * 16 + pair[1])
                .collect(),
            _ => return None,
        };
        let channel = |index: usize| linear(f64::from(bytes[index]) / 255.0);
        Some(Self {
            rgb: [channel(0), channel(1), channel(2)],
            alpha: bytes.get(3).map_or(1.0, |alpha| f64::from(*alpha) / 255.0),
        })
    }

    pub(crate) fn opaque(self) -> Self {
        Self { alpha: 1.0, ..self }
    }

    /// The color that appears when this one covers another. Browsers mix the encoded values.
    pub(crate) fn over(self, below: Self) -> Self {
        let mix = |i: usize| {
            let (top, below) = (encoded(self.rgb[i]), encoded(below.rgb[i]));
            linear(top * self.alpha + below * (1.0 - self.alpha))
        };
        Self {
            rgb: [mix(0), mix(1), mix(2)],
            alpha: 1.0,
        }
    }

    /// `color-mix(in oklab, self share, other)`, for opaque colors.
    pub(crate) fn mixed(self, share: f64, other: Self) -> Self {
        let (a, b) = (to_oklab(self.rgb), to_oklab(other.rgb));
        let mix = |i: usize| a[i] * share + b[i] * (1.0 - share);
        Self {
            rgb: from_oklab([mix(0), mix(1), mix(2)]),
            alpha: 1.0,
        }
    }

    /// WCAG contrast between two opaque colors, from 1 to 21.
    pub(crate) fn contrast(self, other: Self) -> f64 {
        let (a, b) = (self.luminance() + 0.05, other.luminance() + 0.05);
        a.max(b) / a.min(b)
    }

    /// Whether black is easier to read than white on this color.
    pub(crate) fn is_light(self) -> bool {
        self.contrast(BLACK) > self.contrast(WHITE)
    }

    pub(crate) fn to_rgba(self) -> crate::figma::parser::RgbaColor {
        crate::figma::parser::RgbaColor {
            r: encoded(self.rgb[0]).clamp(0.0, 1.0),
            g: encoded(self.rgb[1]).clamp(0.0, 1.0),
            b: encoded(self.rgb[2]).clamp(0.0, 1.0),
            a: self.alpha.clamp(0.0, 1.0),
        }
    }

    pub(crate) fn to_hex(self) -> String {
        self.to_rgba().to_hex()
    }

    fn luminance(self) -> f64 {
        0.2126 * self.rgb[0] + 0.7152 * self.rgb[1] + 0.0722 * self.rgb[2]
    }
}

/// Whether the value cannot end a declaration, a rule or a comment.
pub(crate) fn is_plain(value: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || "#(),./%- ".contains(c);
    value.chars().all(plain)
}

pub(crate) const BLACK: Color = Color {
    rgb: [0.0; 3],
    alpha: 1.0,
};
pub(crate) const WHITE: Color = Color {
    rgb: [1.0; 3],
    alpha: 1.0,
};

#[derive(Clone, Copy)]
struct Number {
    value: f64,
    percent: bool,
}

impl Number {
    /// The value, with 100% being `whole`.
    fn of(self, whole: f64) -> f64 {
        if self.percent {
            self.value / 100.0 * whole
        } else {
            self.value
        }
    }
}

/// Three components and the opacity: `1, 2, 3, 0.5` or `1 2 3 / 0.5`.
fn numbers(source: &str) -> Option<[Number; 4]> {
    let parts: Vec<&str> = if source.contains(',') {
        source.split(',').map(str::trim).collect()
    } else {
        let (components, alpha) = match source.split_once('/') {
            Some((components, alpha)) => (components, Some(alpha.trim())),
            None => (source, None),
        };
        let components: Vec<&str> = components.split_whitespace().collect();
        if components.len() != 3 {
            return None;
        }
        components.into_iter().chain(alpha).collect()
    };
    let numbers: Option<Vec<Number>> = parts.into_iter().map(number).collect();
    match numbers?[..] {
        [a, b, c] => Some([
            a,
            b,
            c,
            Number {
                value: 1.0,
                percent: false,
            },
        ]),
        [a, b, c, alpha] => Some([a, b, c, alpha]),
        _ => None,
    }
}

fn number(source: &str) -> Option<Number> {
    // Rust also reads `1.` and `inf`.
    static SYNTAX: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^-?(?:[0-9]*\.)?[0-9]+(?:[eE]-?[0-9]+)?%?$").expect("valid pattern")
    });
    if !SYNTAX.is_match(source) {
        return None;
    }
    let digits = source.strip_suffix('%');
    let value: f64 = digits.unwrap_or(source).parse().ok()?;
    value.is_finite().then_some(Number {
        value,
        percent: digits.is_some(),
    })
}

fn linear(value: f64) -> f64 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn encoded(value: f64) -> f64 {
    if value <= 0.0031308 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

fn from_hsl(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    let (saturation, lightness) = (saturation.clamp(0.0, 1.0), lightness.clamp(0.0, 1.0));
    let amplitude = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|offset| {
        let k = (offset + hue / 30.0).rem_euclid(12.0);
        linear(lightness - amplitude * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0))
    })
}

fn from_oklab([l, a, b]: [f64; 3]) -> [f64; 3] {
    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
        -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
        -0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_,
    ]
    .map(|channel| channel.clamp(0.0, 1.0))
}

fn to_oklab([r, g, b]: [f64; 3]) -> [f64; 3] {
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn color(value: &str) -> Color {
        Color::parse(value).unwrap_or_else(|| panic!("{value}"))
    }

    #[test]
    fn every_format_gives_the_same_color() {
        for (hex, others) in [
            (
                "#FFFFFF",
                &[
                    "#fff",
                    "#ffff",
                    "#FFFFFFFF",
                    "rgb(255, 255, 255)",
                    "rgb(100% 100% 100%)",
                    "hsl(0 0% 100%)",
                    "oklch(1 0 0)",
                    "oklch(100% 0 0)",
                ][..],
            ),
            ("#FF0000", &["#f00", "oklch(0.62796 0.25768 29.234)"][..]),
            (
                "#000000",
                &["#000", "rgb(0 0 0)", "hsl(120, 50%, 0%)", "oklch(0 0 0)"][..],
            ),
            (
                "#3366CC",
                &[
                    "#36c",
                    "rgb(51 102 204 / 1)",
                    "hsl(220, 60%, 50%)",
                    "hsl(-140 60% 50%)",
                ][..],
            ),
        ] {
            for other in others {
                let (a, b) = (color(hex), color(other));
                let near = a.rgb.iter().zip(b.rgb).all(|(a, b)| (a - b).abs() < 0.003);
                assert!(near && b.alpha == 1.0, "{hex} {other}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn opacity_is_read_and_mixed_like_the_browser_does() {
        for half in [
            "#00000080",
            "rgb(0, 0, 0, 0.502)",
            "rgba(0, 0, 0, 0.502)",
            "rgba(0%, 0%, 0%, 50.2%)",
            "rgb(-0 .0 0e2 / .502)",
            "hsla(0, 0%, 0%, 0.502)",
            "rgb(0 0 0 / 50.2%)",
            "hsl(0 0% 0% / 0.502)",
            "oklch(0 0 0 / 0.502)",
        ] {
            let mixed = color(half).over(WHITE);
            assert!(mixed.contrast(color("#7F7F7F")) < 1.01, "{half}: {mixed:?}");
        }
        assert_eq!(color("#0008").opaque(), BLACK);
    }

    #[test]
    fn invalid_values_are_not_colors() {
        for value in [
            "",
            "red",
            "#12",
            "#12345",
            "#ggg",
            "#é",
            "rgb()",
            "rgb(1, 2)",
            "rgb(1 2 3 4)",
            "rgb(1, 2, 3, 4, 5)",
            "rgb(1, 2 3)",
            "rgb(1 2 3 / )",
            "rgb(1..2 2 3)",
            "rgb(1. 2 3)",
            "rgb(1, 2%, 3)",
            "rgb(inf 0 0)",
            "hsl(0,50,50)",
            "hsl(0, 50%, 50)",
            "oklch(0.5, 0.1, 20)",
            "oklch(0.5 1e200 0)",
            "oklch(1e200 1e200 1e200)",
            "rgb(1e999 0 0)",
            "rgb(nan 0 0)",
            "rgb(1 2 3",
            "rgbaa(1, 2, 3, 1)",
            "hsl(10% 1% 1%)",
            "oklch(0.5 0.1 10%)",
            "var(--x)",
            "rgb(1 2\n3)",
            "rgb(1, 2, 3)/*",
            "#123456\n",
        ] {
            assert_eq!(Color::parse(value), None, "{value}");
        }
    }

    #[test]
    fn contrast_and_mixes_match_known_values() {
        assert!((WHITE.contrast(BLACK) - 21.0).abs() < 0.001);
        assert!((color("#767676").contrast(WHITE) - 4.54).abs() < 0.01);
        assert!(color("#8A8A8A").is_light() && !color("#6E6E6E").is_light());
        // Measured in Chromium: color-mix(in oklab, #000000 30%, #E3E3E3) on #131314.
        let tone = BLACK.mixed(0.3, color("#E3E3E3"));
        assert!((tone.contrast(color("#131314")) - 5.52).abs() < 0.05);
    }
}
