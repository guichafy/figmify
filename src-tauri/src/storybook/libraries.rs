//! Evidence from the repository, kept separate from profile suggestions and registry indexes.
use crate::acp::files::scoped_entry;
use crate::design_systems::registry::package_bases;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use tree_sitter::Parser;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentLibraries {
    pub declared: Vec<String>,
    pub by_file: BTreeMap<String, Vec<String>>,
}

impl ComponentLibraries {
    pub fn imported(&self) -> BTreeSet<&str> {
        self.by_file
            .values()
            .flatten()
            .map(String::as_str)
            .collect()
    }

    /// An ambiguous stack is not a reason to change the generation default.
    pub fn single_base(&self) -> Option<&str> {
        let imported = self.imported();
        match imported.len() {
            0 if self.declared.len() == 1 => Some(&self.declared[0]),
            1 => imported.into_iter().next(),
            _ => None,
        }
    }
}

fn read_small(root: &Path, relative: &str) -> Option<String> {
    let path = scoped_entry(root, relative).ok()?;
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > 1024 * 1024 {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

fn declared(root: &Path) -> Option<Vec<String>> {
    let manifest: Value = serde_json::from_str(&read_small(root, "package.json")?).ok()?;
    let packages: Vec<_> = [
        "dependencies",
        "devDependencies",
        "peerDependencies",
        "optionalDependencies",
    ]
    .iter()
    .filter_map(|key| manifest[*key].as_object())
    .flat_map(|entries| entries.keys().map(String::as_str))
    .collect();
    Some(
        package_bases(&packages)
            .into_iter()
            .map(str::to_owned)
            .collect(),
    )
}

pub(super) struct LibraryScan {
    parser: Parser,
    pub result: ComponentLibraries,
}

impl LibraryScan {
    pub fn new(root: &Path) -> Self {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_typescript::LANGUAGE_TSX.into())
            .expect("TSX grammar");
        Self {
            parser,
            result: ComponentLibraries {
                declared: declared(root).unwrap_or_default(),
                ..Default::default()
            },
        }
    }

    pub fn read(&mut self, root: &Path, relative: &str) {
        if let Some(source) = read_small(root, relative) {
            self.inspect(relative, &source);
        }
    }

    pub fn inspect(&mut self, relative: &str, source: &str) {
        if source.len() > 1024 * 1024
            || !["radix-ui", "@base-ui", "react-aria"]
                .iter()
                .any(|s| source.contains(s))
        {
            return;
        }
        // Inspect real module specifiers, never comments, examples or JSX strings.
        let Some(tree) = self.parser.parse(source, None) else {
            return;
        };
        let root = tree.root_node();
        let mut cursor = root.walk();
        let packages: Vec<_> = root
            .named_children(&mut cursor)
            .filter(|node| matches!(node.kind(), "import_statement" | "export_statement"))
            .filter_map(|node| node.child_by_field_name("source"))
            .filter(|node| node.kind() == "string" && !node.has_error())
            .map(|node| source[node.byte_range()].trim_matches(['\'', '"']))
            .collect();
        let bases = package_bases(&packages);
        if !bases.is_empty() {
            self.result.by_file.insert(
                relative.into(),
                bases.into_iter().map(str::to_owned).collect(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_and_lookalike_packages_do_not_select_a_component_library() {
        let repo = tempfile::tempdir().unwrap();
        std::fs::write(
            repo.path().join("package.json"),
            r#"{"dependencies":{"@radix-ui/colors":"1","@base-ui/utils":"1","react-aria-helper":"1"}}"#,
        ).unwrap();
        let mut scan = LibraryScan::new(repo.path());
        scan.inspect("icons.ts", "export * from '@radix-ui/react-icons';");
        assert!(scan.result.by_file.is_empty());
        assert!(scan.result.declared.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn library_detection_does_not_follow_links_or_read_build_output() {
        let repo = tempfile::tempdir().unwrap();
        let hidden = repo.path().join("dist");
        std::fs::create_dir(&hidden).unwrap();
        for (path, content) in [
            ("package.json", r#"{"dependencies":{"@base-ui/react":"1"}}"#),
            ("Input.tsx", "import '@base-ui/react/input';"),
            ("Menu.js", "import 'radix-ui';"),
        ] {
            std::fs::write(hidden.join(path), content).unwrap();
            std::os::unix::fs::symlink(hidden.join(path), repo.path().join(path)).unwrap();
        }
        let scan = crate::storybook::scan_repository_catalog(repo.path()).unwrap();
        assert!(scan.libraries.by_file.is_empty());
        assert!(scan.libraries.declared.is_empty());
    }
}
