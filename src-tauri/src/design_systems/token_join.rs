//! Compare scale steps before matching by spelling or by the resolved color.
use super::tokens_scanner::RepoTokenEntry;
use crate::figma::tokens::DesignToken;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenMatch {
    pub name: String,
    pub status: String,
    pub target: Option<String>,
    pub ambiguous_with: BTreeSet<String>,
    pub ambiguous_from: BTreeSet<String>,
}

fn scale(s: &str) -> (String, Option<String>) {
    let s = s.to_lowercase();
    let mut parts: Vec<_> = s
        .split(|c: char| !c.is_alphanumeric() && c != '.')
        .filter(|p| !matches!(*p, "" | "color" | "colors" | "var"))
        .map(|p| match p {
            "rounded" => "radius",
            "space" => "spacing",
            _ => p,
        })
        .collect();
    let step = if parts.len() > 1
        && parts.last().is_some_and(|p| {
            p.parse::<f64>().is_ok()
                || matches!(
                    *p,
                    "xs" | "sm" | "md" | "lg" | "xl" | "2xl" | "3xl" | "full"
                )
        }) {
        parts.pop().map(str::to_owned)
    } else {
        None
    };
    (parts.join("-"), step)
}

pub(super) fn join(fig: &DesignToken, repo: &[RepoTokenEntry], format: &str) -> TokenMatch {
    let (stem, step) = scale(&fig.name);
    let mut matches: Vec<_> = repo
        .iter()
        .filter_map(|r| {
            let (name, n) = scale(&r.name);
            let score = if fig.mapped_code_token.as_ref() == Some(&r.name) {
                4
            } else if n != step {
                return None;
            } else if r.name.eq_ignore_ascii_case(&fig.css_var) {
                3
            } else if name == stem && !stem.is_empty() {
                2
            } else if fig.value.starts_with('#')
                && r.token_type == "color"
                && r.value.trim().eq_ignore_ascii_case(&fig.value)
            {
                1
            } else {
                return None;
            };
            Some((score, r))
        })
        .collect();
    matches.sort_by(|(a, x), (b, y)| {
        b.cmp(a)
            .then_with(|| (&x.name, &x.file_path).cmp(&(&y.name, &y.file_path)))
    });
    let mut out = TokenMatch {
        name: fig.name.clone(),
        status: "missing".into(),
        target: None,
        ambiguous_with: BTreeSet::new(),
        ambiguous_from: BTreeSet::new(),
    };
    if let Some((_, first)) = matches.first() {
        out.status = "matched".into();
        out.target = Some(first.name.clone());
        for (_, r) in &matches {
            if r.name != first.name {
                out.ambiguous_with.insert(r.name.clone());
            } else {
                out.ambiguous_from.insert(r.file_path.clone());
            }
        }
        if out.ambiguous_from.len() < 2 {
            out.ambiguous_from.clear();
        }
    } else if format == "tailwind-v4" && stem == "spacing" {
        if let Some(n) = step.filter(|s| s.parse::<f64>().is_ok_and(|n| n.is_finite() && n >= 0.)) {
            out.status = "framework-builtin".into();
            out.target = Some(format!("p-{n} / gap-{n}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steps_gate_hex_matches_and_preserve_tailwind_builtins() {
        let make =
            |name: &str| DesignToken::profile_token("id", name, "", "", "color", "#123456", "");
        let entry = |name: &str, file: &str| RepoTokenEntry {
            name: name.into(),
            value: "#123456".into(),
            token_type: "color".into(),
            file_path: file.into(),
            mode: "Light".into(),
        };
        let repo = [
            entry("--color-primary-500", "a"),
            entry("--color-primary-500", "b"),
            entry("--other-500", "a"),
            entry("--radius-lg", "a"),
        ];
        let lookup = |s| join(&make(s), &repo, "tailwind-v4");
        assert_eq!(lookup("Primary/50").status, "missing");
        assert_eq!(lookup("Primary/500").ambiguous_from.len(), 2);
        assert!(lookup("Primary/500").ambiguous_with.contains("--other-500"));
        assert_eq!(lookup("rounded/lg").target.unwrap(), "--radius-lg");
        assert_eq!(lookup("spacing/4").status, "framework-builtin");
        assert_eq!(join(&make("spacing/4"), &[], "css-vars").status, "missing");
    }
}
