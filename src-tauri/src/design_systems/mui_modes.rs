//! Tells whether the MUI themes of a repository have light and dark modes. It reads the code as text,
//! so what it does not recognize is no evidence.
use regex::Regex;
use std::sync::LazyLock;

/// What the theme files read so far say.
#[derive(Default)]
pub(super) struct MuiModes {
    light: bool,
    dark: bool,
    switches: bool,
}

enum Mode {
    Light,
    Dark,
    Switches,
    Unknown,
}

impl MuiModes {
    pub(super) fn read(&mut self, content: &str) {
        // Not `theme.colorSchemes`, which only reads it.
        static COLOR_SCHEMES: LazyLock<Regex> =
            LazyLock::new(|| pattern(r#"(?:^|[^.\w$"-])colorSchemes\s*[:,}]|"colorSchemes"\s*:"#));
        // A property or a variable, which may have a type: `const darkPalette: PaletteOptions = {`.
        static PALETTE: LazyLock<Regex> =
            LazyLock::new(|| pattern(r#"(?i)palette[\w$]*"?\s*(?::\s*[\w.<>]+\s*=|[:=])\s*\{"#));
        static CREATE_THEME: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"\bcreateTheme\s*\(\s*\{"));

        let code = without_comments_and_texts(content);
        self.switches |= COLOR_SCHEMES.is_match(&code);
        for palette in PALETTE.find_iter(&code) {
            for (key, value) in entries(&code[palette.end()..]) {
                if key == "mode" {
                    match mode_of(value, &code) {
                        Mode::Light => self.light = true,
                        Mode::Dark => self.dark = true,
                        Mode::Switches => self.switches = true,
                        Mode::Unknown => {}
                    }
                }
            }
        }
        for call in CREATE_THEME.find_iter(&code) {
            for (key, value) in entries(&code[call.end()..]) {
                // A theme with a palette is light when nothing says otherwise.
                if let ("palette", Some(palette)) = (key, value.strip_prefix('{')) {
                    self.light |= entries(palette)
                        .iter()
                        .all(|(key, _)| !["mode", "..."].contains(key));
                }
            }
        }
    }

    pub(super) fn has_two(&self) -> bool {
        self.switches || (self.light && self.dark)
    }
}

fn pattern(source: &str) -> Regex {
    Regex::new(source).expect("valid pattern")
}

/// Leaves out comments and the contents of texts, except for the words that this module looks for.
fn without_comments_and_texts(content: &str) -> String {
    let mut code = String::with_capacity(content.len());
    let mut chars = content.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|c| *c != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut last = ' ';
                for c in chars.by_ref() {
                    if last == '*' && c == '/' {
                        break;
                    }
                    last = c;
                }
                code.push(' ');
            }
            ('"' | '\'' | '`', _) => {
                let mut text = String::new();
                while let Some(next) = chars.next() {
                    // An apostrophe between tags starts no text, and only templates have more than one line.
                    if next == c || (next == '\n' && c != '`') {
                        break;
                    }
                    text.push(next);
                    if next == '\\' {
                        text.extend(chars.next());
                    }
                }
                let known =
                    ["light", "dark", "mode", "palette", "colorSchemes"].contains(&text.as_str());
                code += &format!("\"{}\"", if known { &text } else { "" });
            }
            _ => code.push(c),
        }
    }
    code
}

/// The keys and values of an object, from the code after its `{`. The key of a spread is `...`.
fn entries(code: &str) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let (mut depth, mut start, mut colon) = (0, 0, None);
    for (at, c) in code.char_indices() {
        match c {
            '{' | '[' | '(' => depth += 1,
            '}' | ']' | ')' if depth > 0 => depth -= 1,
            ':' if depth == 0 && colon.is_none() => colon = Some(at),
            ',' | '}' if depth == 0 => {
                let entry = code[start..at].trim();
                if entry.starts_with("...") {
                    found.push(("...", entry));
                } else if !entry.is_empty() {
                    let (key, value) = colon.map_or((entry, entry), |colon| {
                        (&code[start..colon], &code[colon + 1..at])
                    });
                    found.push((key.trim().trim_matches('"'), value.trim()));
                }
                if c == '}' {
                    break;
                }
                (start, colon) = (at + 1, None);
            }
            _ => {}
        }
    }
    found
}

fn literal(value: &str) -> Option<Mode> {
    let value = value
        .split(" as ")
        .next()
        .unwrap_or(value)
        .split(" satisfies ")
        .next();
    match value.unwrap_or_default().trim() {
        r#""light""# => Some(Mode::Light),
        r#""dark""# => Some(Mode::Dark),
        _ => None,
    }
}

/// What a `palette.mode` is: one mode, something that switches or something that this file does not tell.
fn mode_of(value: &str, code: &str) -> Mode {
    static PATH: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^([A-Za-z_$][\w$]*)((?:\??\.[\w$]+)*)$"));
    static UNION: LazyLock<Regex> = LazyLock::new(|| pattern(r#"^"\w+"\s*\|\s*""#));
    if let Some(mode) = literal(value) {
        return mode;
    }
    let Some(path) = PATH.captures(value) else {
        // The type of a mode, such as `"light" | "dark"`, does not switch it.
        return if UNION.is_match(value) {
            Mode::Unknown
        } else {
            Mode::Switches
        };
    };
    let (name, members) = (&path[1], &path[2]);
    if name == "string" || name.starts_with(|c: char| c.is_ascii_uppercase()) {
        return Mode::Unknown;
    }
    let name = regex::escape(name);
    if pattern(&format!(r#"\bimport\b[^;"]*[\s,{{]{name}[\s,}}][^;"]*""#)).is_match(code) {
        return Mode::Unknown;
    }
    let constant = pattern(&format!(r"\bconst\s+{name}\s*(?::[^=;]+)?=\s*([^;,\n]+)"));
    match constant.captures(code) {
        Some(found) if members.is_empty() => literal(&found[1]).unwrap_or(Mode::Switches),
        Some(found) if found[1].starts_with('{') => Mode::Unknown,
        _ => Mode::Switches,
    }
}
