//! Writes the names and values of tokens in a stylesheet. A design file has any text, and one that the
//! tools of a project cannot read would break its build.
//!
//! A value is written as it is only when [`is_value`] recognizes all of it. Everything else becomes a
//! CSS string. The rule does not depend on the type of the token, because shadows, gradients, easings
//! and font stacks have none of their own: they arrive as texts.
use regex::Regex;
use std::sync::LazyLock;

/// Functions whose arguments are again values, numbers or words.
const FUNCTIONS: &str = "rgb rgba hsl hsla hwb lab lch oklab oklch color color-mix light-dark \
    linear-gradient radial-gradient conic-gradient repeating-linear-gradient \
    repeating-radial-gradient repeating-conic-gradient cubic-bezier steps linear \
    blur brightness contrast drop-shadow grayscale hue-rotate invert opacity saturate sepia \
    matrix matrix3d perspective rotate rotate3d rotatex rotatey rotatez scale scale3d scalex scaley \
    scalez skew skewx skewy translate translate3d translatex translatey translatez \
    minmax repeat fit-content circle ellipse inset polygon";
/// Functions that calculate, whose arguments also have operators and parentheses.
const MATH: &str =
    "calc min max clamp round mod rem abs sign sin cos tan asin acos atan atan2 pow \
    sqrt hypot log exp";

/// No real value comes close, and the tools of a project also have a limit.
const MAX_DEPTH: usize = 16;

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("valid pattern")
}

/// Whether a custom property can have the name.
pub(crate) fn is_name(name: &str) -> bool {
    // Tailwind has names such as `--spacing-1\.5`.
    static NAME: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^--(?:[\p{L}\p{M}\p{N}_-]|\\[./%])+$"));
    NAME.is_match(name)
}

/// The value, or a CSS string with the same text when it is not clearly a value.
pub(crate) fn css_value(value: &str) -> String {
    if is_value(value) {
        return value.into();
    }
    // Vite changes these even inside strings. Two strings in a row have the same text for `content`,
    // while escaping the character does not help: Tailwind writes it back.
    let mut strings = Vec::new();
    let mut start = 0;
    for found in CHANGED_BY_VITE.find_iter(value) {
        let end = if found.as_str().starts_with('@') {
            found.start() + 1
        } else {
            found.end() - 1
        };
        strings.push(css_string(&value[start..end]));
        start = end;
    }
    strings.push(css_string(&value[start..]));
    strings.join(" ")
}

static CHANGED_BY_VITE: LazyLock<Regex> =
    LazyLock::new(|| pattern(r"(?i)(?:url|image-set)\(|@(?:import|charset)"));

/// Whether the build keeps the address of `url()`. Vite looks for the file of any address that is not
/// external, and a design file knows none of the project: `@/a.png`, `?a` or `react/a.png` can be an
/// error, and any file that it did find would be copied to the build.
fn is_address(address: &str, quoted: bool) -> bool {
    static KEPT: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^(?:(?:https?:)?//|data:|#[\p{L}\p{N}_-]+$)"));
    // Vite changes these even in an address that it keeps.
    static CHANGED: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?i)@(?:import|charset)|image-set\("));
    let text = match quoted {
        true => &address[1..address.len() - 1],
        false => address,
    };
    // Images in the address itself use `url(#a)`.
    let nested = !text.starts_with("data:") && text.to_ascii_lowercase().contains("url(");
    KEPT.is_match(text)
        && !CHANGED.is_match(text)
        && !nested
        && (quoted || has_closed_brackets(text))
}

/// Tailwind counts brackets in an address without quotes too.
fn has_closed_brackets(address: &str) -> bool {
    let mut depth = 0;
    let never_negative = address.chars().all(|c| {
        depth += match c {
            '[' => 1,
            ']' => -1,
            _ => 0,
        };
        depth >= 0
    });
    never_negative && depth == 0
}

/// Whether media and container queries accept the value as a width.
pub(crate) fn is_length(value: &str) -> bool {
    static LENGTH: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)^(?:0|[+-]?(?:[0-9]+(?:\.[0-9]+)?|\.[0-9]+)(?:px|rem|em|ch|ex|vw|vh|cm|mm|in|pt|pc))$",
        )
    });
    LENGTH.is_match(value)
}

fn css_string(text: &str) -> String {
    let mut string = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => string.extend(['\\', c]),
            c if c.is_control() => string += &format!("\\{:x} ", c as u32),
            c => string.push(c),
        }
    }
    string + "\""
}

/// Whether the whole text is made of what values have: words, numbers with or without a unit,
/// hexadecimal colors, closed strings, grid line names and known functions of these, separated by
/// spaces, commas or slashes. Such a text cannot end a declaration, leave it open or be an invalid
/// token, even when it means nothing, like `Comprar agora`.
pub(crate) fn is_value(value: &str) -> bool {
    let comment = value.contains("/*") || value.contains("*/");
    !comment && list(value, false, 0) == Some("")
}

/// Reads the list at the start of `rest`. Gives what comes after it: nothing or a `)`.
fn list(mut rest: &str, math: bool, depth: usize) -> Option<&str> {
    let separators: &[char] = if math {
        &[',', '/', '+', '-', '*']
    } else {
        &[',', '/']
    };
    if depth > MAX_DEPTH {
        return None;
    }
    loop {
        rest = item(rest.trim_start_matches(' '), math, depth)?;
        let after = rest.trim_start_matches(' ');
        if after.is_empty() || after.starts_with(')') {
            return Some(after);
        }
        if let Some(next) = after.strip_prefix(separators) {
            rest = next;
        } else if after.len() == rest.len() {
            return None;
        }
    }
}

/// Reads one item at the start of `rest` and gives what comes after it.
fn item(rest: &str, math: bool, depth: usize) -> Option<&str> {
    // In a string, only what no reader of stylesheets, ours included, takes for the end of a rule.
    static STRING: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r#"^(?:"(?:[^"\\{}\p{Cc}]|\\[0-9a-fA-F"'\\])*"|'(?:[^'\\{}\p{Cc}]|\\[0-9a-fA-F"'\\])*')"#,
        )
    });
    static SIMPLE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(concat!(
            r"^(?:[+-]?(?:[0-9]+(?:\.[0-9]+)?|\.[0-9]+)(?:[eE][+-]?[0-9]+)?(?:%|[A-Za-z]+)?",
            r"|#(?:[0-9A-Fa-f]{8}|[0-9A-Fa-f]{6}|[0-9A-Fa-f]{3,4})\b",
            r"|-{0,2}[\p{L}_][\p{L}\p{M}\p{N}_-]*",
            r"|\[[\p{L}\p{M}\p{N}_ -]*\])",
        ))
    });
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^[^\s"'()\\{}\p{Cc}]+"#));

    if let Some(string) = STRING.find(rest) {
        let changed = CHANGED_BY_VITE.is_match(string.as_str());
        return (!changed).then(|| &rest[string.end()..]);
    }
    if let Some(inside) = rest.strip_prefix('(').filter(|_| math) {
        return list(inside, true, depth + 1)?.strip_prefix(')');
    }
    let simple = SIMPLE.find(rest)?;
    let after = &rest[simple.end()..];
    let Some(arguments) = after.strip_prefix('(') else {
        return Some(after);
    };
    let name = simple.as_str().to_ascii_lowercase();
    let known = |names: &str| names.split_whitespace().any(|known| known == name);
    let arguments = arguments.trim_start_matches(' ');
    let end = match name.as_str() {
        "var" | "env" => {
            let word = SIMPLE.find(arguments)?;
            let named = match name.as_str() {
                "var" => is_name(word.as_str()),
                _ => word.as_str().starts_with(|c: char| c.is_alphabetic()),
            };
            let after = arguments[word.end()..].trim_start_matches(' ');
            match after.strip_prefix(',').filter(|_| named) {
                // The value after the comma may be empty.
                Some(other) if other.trim_start_matches(' ').starts_with(')') => {
                    other.trim_start_matches(' ')
                }
                Some(other) => list(other, math, depth + 1)?,
                None => Some(after).filter(|_| named)?,
            }
        }
        "url" => {
            let quoted = STRING.find(arguments);
            let address = quoted.or_else(|| ADDRESS.find(arguments))?;
            if !is_address(address.as_str(), quoted.is_some()) {
                return None;
            }
            arguments[address.end()..].trim_start_matches(' ')
        }
        _ if known(MATH) => list(arguments, true, depth + 1)?,
        _ if known(FUNCTIONS) => list(arguments, false, depth + 1)?,
        _ => return None,
    };
    end.strip_prefix(')')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_written_as_they_are() {
        for value in [
            "#fff",
            "#4F46E5",
            "#4F46E580",
            "rgb(1, 2, 3)",
            "rgba(0,0,0,.5)",
            "hsl(210 40% 98% / 0.5)",
            "oklch(0.7 0.1 -20)",
            "oklch(from var(--brand) calc(l * 0.8) c h)",
            "color(display-p3 1 0.5 0)",
            "color-mix(in oklab, #6366F1 30%, var(--text, #E3E3E3))",
            "transparent",
            "var(--primary)",
            "var( --água , )",
            "env(safe-area-inset-top, 20px)",
            "16px",
            "-0.5rem",
            "1.5",
            "1e3px",
            "50%",
            "0",
            "16 / 9",
            "calc(100% - (2 * var(--gap, 8px)) + -1px)",
            "clamp(1rem, 2.5vw + 1rem, 3rem)",
            "true",
            "0 4px 12px 0 rgba(0, 0, 0, 0.25), inset 0 0 0 1px #FFFFFF1A",
            "linear-gradient(135deg, #6366F1 0%, rgb(236 72 153 / 80%) 100%)",
            "radial-gradient(circle at 50% 50%, #fff, transparent 60%)",
            "cubic-bezier(0.4, 0, 0.2, 1)",
            "linear(0, 0.5 50%, 1)",
            "steps(4, jump-end)",
            "\"SF Pro\", -apple-system, 'Segoe UI', Söhne, sans-serif",
            "700 24px/32px \"Inter\"",
            "italic 700 1rem/1.5 Open Sans, sans-serif",
            "opacity 200ms ease-in-out",
            "blur(8px) drop-shadow(0 1px 2px #0008)",
            "[full-start] minmax(1rem, 1fr) [full-end]",
            "url(https://exemplo.com/a.png)",
            "url(\"data:image/png;base64,AAAA\")",
            "url(\"data:image/svg+xml,%3Csvg fill='url(%23a)'/%3E\")",
            "url(https://exemplo.com/a?f[]=1&g[b]=2)",
            "url('https://exemplo.com/a[1.png')",
            "url(//cdn.exemplo.com/a.png)",
            "url(#sombra)",
            "url('data:image/svg+xml,<svg fill=\"url(#a)\"/>')",
            "\"\\201C\" '\\'' \"a; b\"",
            "Promoção de Verão",
        ] {
            assert_eq!(css_value(value), value);
        }
    }

    #[test]
    fn other_texts_become_strings() {
        for value in [
            "",
            " ",
            "Compre agora!",
            "Olá 👋",
            "“Olá”",
            "R$ 10,00 à vista",
            "a: b",
            "a;",
            "a, ",
            ", a",
            "a // b",
            "1..2",
            "#promo",
            "#12345",
            "a@b.com",
            "Segunda - Sexta",
            "?",
            "16px !important",
            "(a)",
            "a)",
            "(a] b",
            "([)]",
            "calc((1px])",
            "calc(1px",
            "calc()",
            "rgb(",
            "rgb(a;b)",
            "[a",
            "[(a)]",
            "'a",
            "\"a",
            "\"a\"b",
            "\"a\\\"",
            "\"{\"",
            "/* a",
            "\"*/\"",
            "a\tb",
            "a\nb",
            "var(x)",
            "var()",
            "var(--)",
            "var(--x",
            "var(--x y)",
            "var(--x, })",
            "env()",
            "env(1)",
            "env(--x)",
            "url()",
            "url(a b)",
            "url(a'b')",
            "url(\"a\" b)",
            "url(a",
            "url(https://exemplo.com/@important/logo.png)",
            "url(\"https://exemplo.com/@importados/logo.png\")",
            "url( '@Charset' )",
            "url(https://exemplo.com/a[1.png)",
            "url(https://exemplo.com/a]b[c)",
            "url(@/imagens/logo.png)",
            "url(?x)",
            "url(node:fs)",
            "url(react/a.png)",
            "url(../../api/openapi.yaml)",
            "url(/imagens/logo.png)",
            "url(logo.png)",
            "url('//exemplo.com/url(a')",
            "url('https://exemplo.com/image-set(a)')",
            "var(--x, url(//a[b))",
            "linear-gradient(url(//a[b), #fff)",
            "theme(x)",
            "--theme(x)",
            "--spacing(4)",
            "preço(10)",
            "https://exemplo.com/*",
        ] {
            assert!(!is_value(value), "{value}");
        }
        let nested = |depth: usize| format!("{}1px{}", "calc(".repeat(depth), ")".repeat(depth));
        assert!(is_value(&nested(MAX_DEPTH)));
        assert!(!is_value(&nested(MAX_DEPTH + 1)) && !is_value(&nested(100_000)));
        assert!(!is_value(&"calc(".repeat(100_000)));
    }

    #[test]
    fn strings_have_nothing_that_vite_changes() {
        for (value, expected) in [
            ("Use url(foto !.png)", r#""Use url" "(foto !.png)""#),
            ("URL(a b) image-set(c)", r#""URL" "(a b) image-set" "(c)""#),
            (
                "Escreva @import \"a.css\";",
                r#""Escreva @" "import \"a.css\";""#,
            ),
            ("\"url(a.png)\", 'b'", r#""\"url" "(a.png)\", 'b'""#),
            ("curl (a)", r#""curl (a)""#),
            (
                "url(https://x.com/@importados/a.png)",
                r#""url" "(https://x.com/@" "importados/a.png)""#,
            ),
        ] {
            assert_eq!(css_value(value), expected);
        }
    }
}
