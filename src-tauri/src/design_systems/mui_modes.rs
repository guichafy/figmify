//! Tells whether the MUI themes of a repository have light and dark modes. It reads the code as text,
//! so what it does not recognize is no evidence.
use regex::Regex;
use std::sync::LazyLock;

/// What the theme files read so far say.
#[derive(Default)]
pub(crate) struct MuiModes {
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
    pub(crate) fn read(&mut self, content: &str) {
        // Not `theme.colorSchemes`, which only reads it.
        static COLOR_SCHEMES: LazyLock<Regex> =
            LazyLock::new(|| pattern(r#"(?:^|[^.\w$"-])colorSchemes\s*[:,}]|"colorSchemes"\s*:"#));
        // A property or a variable, which may have a type: `const darkPalette: PaletteOptions = {`.
        static PALETTE: LazyLock<Regex> =
            LazyLock::new(|| pattern(r#"(?i)palette[\w$]*"?\s*[:=]"#));
        static ANNOTATION: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[\w.<>]+\s*=\s*([^=\s])"));
        static CREATE_THEME: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"\bcreateTheme\s*\(\s*\{"));

        let code = without_comments_and_texts(content);
        self.switches |= COLOR_SCHEMES.is_match(&code);
        for palette in PALETTE.find_iter(&code) {
            let value = expression(&code[palette.end()..]);
            let annotated = ANNOTATION.captures(value).and_then(|found| found.get(1));
            let value = annotated.map_or(value, |start| &value[start.start()..]);
            let Some(object) = value.strip_prefix('{') else {
                self.switches |= is_chosen_by_mode(value, &code);
                continue;
            };
            for (key, value) in entries(object) {
                if key == "mode" {
                    match mode_of(value, &code) {
                        Mode::Light => self.light = true,
                        Mode::Dark => self.dark = true,
                        Mode::Switches => self.switches = true,
                        Mode::Unknown => {}
                    }
                } else if key == "..." {
                    self.switches |= is_chosen_by_mode(&value[key.len()..], &code);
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

    /// Whether the only mode is light. `None` when there are two or when nothing says it.
    pub(crate) fn only_light(&self) -> Option<bool> {
        (!self.switches && self.light != self.dark).then_some(self.light)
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

/// The value at the start of the code, up to what ends it. Without a semicolon, that is a line break
/// that the code on neither side continues.
fn expression(code: &str) -> &str {
    static CONTINUED: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?:^|[?:=&|+.*/<>!-])\s*$"));
    static CONTINUES: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"^\s*(?:[?:=&|+.*/<>!-]|(?:as|satisfies)\b)"));
    let mut depth = 0;
    let end = code.char_indices().find(|(at, c)| {
        match c {
            '{' | '[' | '(' => depth += 1,
            '}' | ']' | ')' => depth -= 1,
            _ => {}
        }
        let ended = match c {
            ',' | ';' => true,
            '\n' => !CONTINUED.is_match(&code[..*at]) && !CONTINUES.is_match(&code[*at..]),
            _ => false,
        };
        depth < 0 || (depth == 0 && ended)
    });
    code[..end.map_or(code.len(), |(at, _)| at)].trim()
}

/// Without the type and the parentheses that it needs: `(mode as PaletteMode)`.
fn untyped(value: &str) -> &str {
    static TYPE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\s(?:as|satisfies)\s"));
    let mut value = value.trim();
    loop {
        let inside = value
            .strip_prefix('(')
            .and_then(|value| value.strip_suffix(')'));
        // Not the type of something inside, as in `palettes[mode as PaletteMode]`.
        let closed = |text: &str| {
            text.matches(['(', '[', '{']).count() == text.matches([')', ']', '}']).count()
        };
        let mut types = TYPE.find_iter(value);
        let whole = types.find(|found| closed(&value[..found.start()]));
        let next = match whole {
            _ if inside.is_some() => inside.unwrap_or(value),
            Some(found) => &value[..found.start()],
            None => return value,
        };
        value = next.trim();
    }
}

/// What decides each conditional value in the code: what comes right before its `?`, also inside a call
/// or a function. Neither `?.`, `??` nor an optional of TypeScript, such as `mode?: PaletteMode`.
fn conditions(code: &str) -> Vec<&str> {
    let mut found = Vec::new();
    // Where the current expression starts, and those around the open brackets.
    let (mut start, mut outside) = (0, Vec::new());
    let mut last = ' ';
    let mut chars = code.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map_or(' ', |(_, next)| *next);
        match c {
            '{' | '[' | '(' => {
                outside.push(start);
                start = at + 1;
            }
            '}' | ']' | ')' => start = outside.pop().unwrap_or(at + 1),
            ',' | ':' | ';' => start = at + 1,
            // An assignment or an arrow, and not a comparison.
            '=' if !matches!(last, '=' | '!' | '<' | '>') && next != '=' => {
                start = at + if next == '>' { 2 } else { 1 };
            }
            '?' if matches!(next, '.' | '?') => {
                chars.next();
            }
            '?' => {
                let optional = code[at + 1..].trim_start().starts_with([':', ',', ')']);
                if !optional {
                    let choice = &code[start..at];
                    // Statements before it may not end with a semicolon.
                    found.push(choice.rsplit_once("return ").map_or(choice, |(_, choice)| choice));
                }
                start = at + 1;
            }
            _ => {}
        }
        last = c;
    }
    found
}

/// Whether a palette is one of several, chosen by a mode that switches: `dark ? a : b` or
/// `palettes[mode]`. Other choices, such as the brand, say nothing.
fn is_chosen_by_mode(palette: &str, code: &str) -> bool {
    static MODE: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"(?:\b(?:dark|light|mode|scheme)|Dark|Light|Mode|Scheme)(?:\b|[A-Z_])")
    });
    static INDEX: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)^[\w$.]+\[(.+)\]$"));
    static COMPARISON: LazyLock<Regex> = LazyLock::new(|| pattern(r"[!=]==?"));

    let index = INDEX.captures(untyped(palette)).and_then(|found| found.get(1));
    let mut choices = conditions(palette);
    choices.extend(index.map(|index| index.as_str()));
    choices.into_iter().any(|choice| {
        let mut sides = COMPARISON.split(choice).map(untyped);
        // Compared with a literal, what decides is the other side.
        let subject = sides.find(|side| literal(side).is_none());
        subject.is_some_and(|subject| {
            let subject = subject.trim_start_matches('!');
            MODE.is_match(subject) && matches!(mode_of(subject, code), Mode::Switches)
        })
    })
}

fn literal(value: &str) -> Option<Mode> {
    match untyped(value) {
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
    let value = untyped(value);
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
        Some(found) if matches!(found[1].trim(), "true" | "false") => Mode::Unknown,
        Some(found) if members.is_empty() => literal(&found[1]).unwrap_or(Mode::Switches),
        Some(found) if found[1].starts_with('{') => Mode::Unknown,
        _ => Mode::Switches,
    }
}
