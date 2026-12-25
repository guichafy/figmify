//! Hashes everything that decides what a dependency install downloads and executes, so an approval
//! falls when any of it changes. Runs no command and keeps no path or content.
//!
//! When something cannot be read or followed, the revision is marked incomplete. It still changes
//! with the files that could be read, but an incomplete revision is never trusted.

use super::detect::{read_limited, sha256_b64, PackageManager};
use crate::acp::files::scoped_entry;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;
use std::io::{BufReader, ErrorKind, Read};
use std::path::{Path, PathBuf};

/// Lockfiles are often larger than the manifest limit used by the server detection.
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Entries listed while looking for workspace packages. The interface polls this.
const MAX_ENTRIES: usize = 20_000;

const PNPM_WORKSPACE: &str = "pnpm-workspace.yaml";
/// pnpm also reads the last two, which are hashed but not parsed.
const MANIFESTS: &[&str] = &["package.json", "package.yaml", "package.json5"];
/// These change what an install executes without touching a manifest: registries, script shell and
/// `ignore-scripts`, Yarn's own executable, plugins and script variables, Corepack's source of
/// package managers, overrides, hooks, the implicit native build that npm runs when `binding.gyp`
/// exists, and the version files that can point an asdf or mise shim at a folder of the repository.
const CONFIGS: &[&str] = &[
    ".npmrc",
    ".yarnrc",
    ".yarnrc.yml",
    ".env.yarn",
    ".corepack.env",
    ".pnpmfile.cjs",
    ".pnpmfile.mjs",
    "pnpmfile.js",
    PNPM_WORKSPACE,
    "bunfig.toml",
    "binding.gyp",
    ".tool-versions",
    "mise.toml",
    ".mise.toml",
    "mise.local.toml",
    ".mise.local.toml",
    "mise/config.toml",
    "mise/config.local.toml",
    ".mise/config.toml",
    ".mise/config.local.toml",
    ".config/mise.toml",
    ".config/mise.local.toml",
    ".config/mise/config.toml",
    ".config/mise/config.local.toml",
    ".config/mise/mise.toml",
    ".config/mise/mise.local.toml",
];
/// With these, mise reads further files chosen by a name or pattern in them, which this module
/// does not follow.
const OPEN_ENDED_CONFIGS: &[&str] = &[
    ".miserc.toml",
    ".miserc.local.toml",
    ".config/miserc.toml",
    "mise/conf.d",
    ".mise/conf.d",
    ".config/mise/conf.d",
];
/// Bun loads these from the folder it installs in and accepts its registry from them. They only
/// count for Bun, because in other projects they hold app settings that change often.
const BUN_ENV: &[&str] = &[
    ".env",
    ".env.local",
    ".env.development",
    ".env.development.local",
    ".env.production",
    ".env.production.local",
    ".env.test",
    ".env.test.local",
];
const LOCKS: &[&str] = &[
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lock",
    "bun.lockb",
];
/// Protocols whose packages come from elsewhere or are workspace packages, already hashed. Local
/// folders and tarballs have scripts that this hash does not cover, so anything else is refused.
const KNOWN_PROTOCOLS: &[&str] = &[
    "npm", "jsr", "workspace", "catalog", "http", "https", "git", "git+http", "git+https",
    "git+ssh", "ssh", "github", "gitlab", "bitbucket", "gist",
];
const GLOB: &[char] = &['*', '?', '[', '{', '('];

/// Whether a file written at `path` would choose packages by itself. APFS also opens a known name
/// written with equivalent Unicode letters, so any other alphabet counts as one.
pub(crate) fn chooses_packages(path: &str) -> bool {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    !path.is_ascii() || MANIFESTS.iter().chain(LOCKS).any(|known| known.eq_ignore_ascii_case(name))
}

pub(super) struct Revision {
    /// Root, package manager, manifests, configuration and locks.
    pub hash: String,
    /// The same files without the locks, which the package manager itself may rewrite.
    pub manifests: String,
    /// What is left without the root `package.json` too, which a package manager also rewrites.
    pub settings: String,
    pub complete: bool,
}

impl Revision {
    /// `root` must be canonical.
    pub(super) fn read(root: &Path, manager: PackageManager) -> Self {
        let mut inputs = Inputs {
            root,
            manager,
            files: BTreeSet::new(),
            complete: !belongs_to_parent_workspace(root),
            listed: 0,
        };
        inputs.collect();

        // A missing file has no record at all, so it never matches an empty one.
        let tag: &[u8] = if inputs.complete { b"complete" } else { b"incomplete" };
        let mut all: Vec<&[u8]> = vec![
            b"figmify-install-v1",
            root.as_os_str().as_encoded_bytes(),
            manager.binary_name().as_bytes(),
            tag,
        ];
        let mut manifests: Vec<&[u8]> = vec![b"figmify-install-manifests-v1", tag];
        let mut settings: Vec<&[u8]> = vec![b"figmify-install-settings-v1", tag];
        for (path, digest) in &inputs.files {
            let record = [path.as_bytes(), digest.as_bytes()];
            all.extend(record);
            let name = path.rsplit('/').next().unwrap_or(path);
            if !LOCKS.contains(&name) {
                manifests.extend(record);
                if path != "package.json" {
                    settings.extend(record);
                }
            }
        }
        Self {
            hash: sha256_b64(&all),
            manifests: sha256_b64(&manifests),
            settings: sha256_b64(&settings),
            complete: inputs.complete,
        }
    }
}

/// Fingerprint of the named root files, present or not. `None` when one cannot be verified.
pub(crate) fn files_digest(root: &Path, names: &[&str]) -> Option<String> {
    let digests: Option<Vec<_>> = names.iter().map(|name| entry_digest(root, name)).collect();
    Some(named_digest(names, &digests?))
}

/// As `files_digest`, but only notes which files cannot be verified. It tells whether what a person
/// saw changed, and never what may run.
pub(crate) fn readable_files_digest(root: &Path, names: &[&str]) -> String {
    let digest = |name: &&str| entry_digest(root, name).unwrap_or_else(|| "unverified".into());
    named_digest(names, &names.iter().map(digest).collect::<Vec<_>>())
}

fn entry_digest(root: &Path, name: &str) -> Option<String> {
    let path = scoped_entry(root, name).ok()?;
    match fs::symlink_metadata(&path) {
        Ok(_) => digest(&path),
        Err(error) if error.kind() == ErrorKind::NotFound => Some("missing".into()),
        Err(_) => None,
    }
}

fn named_digest(names: &[&str], digests: &[String]) -> String {
    let pairs = names.iter().zip(digests);
    let parts: Vec<&[u8]> = pairs.flat_map(|(name, digest)| [name.as_bytes(), digest.as_bytes()]).collect();
    sha256_b64(&parts)
}

/// Streams the raw bytes: locks can be large, and `bun.lockb` is not text.
fn digest(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    if !file.metadata().ok()?.is_file() {
        return None;
    }
    let mut reader = BufReader::with_capacity(64 * 1024, file).take(MAX_FILE_BYTES + 1);
    let mut hash = Sha256::new();
    let mut buffer = [0; 16 * 1024];
    let mut total = 0;
    loop {
        match reader.read(&mut buffer).ok()? {
            0 => break,
            read => {
                total += read as u64;
                hash.update(&buffer[..read]);
            }
        }
    }
    (total <= MAX_FILE_BYTES).then(|| URL_SAFE_NO_PAD.encode(hash.finalize()))
}

/// Package managers look for a workspace above the selected folder and then install from there,
/// running scripts that this revision does not cover.
fn belongs_to_parent_workspace(root: &Path) -> bool {
    root.ancestors().skip(1).any(|parent| {
        if parent.join(PNPM_WORKSPACE).exists() {
            return true;
        }
        let manifest = parent.join("package.json");
        // Opening a FIFO would block forever.
        manifest.is_file()
            && read_limited(&manifest)
                .ok()
                .and_then(|text| serde_json::from_str::<Value>(&text).ok())
                // An unreadable manifest may declare workspaces.
                .is_none_or(|manifest| !manifest["workspaces"].is_null())
    })
}

struct Inputs<'a> {
    root: &'a Path,
    manager: PackageManager,
    /// Path relative to the root and content digest.
    files: BTreeSet<(String, String)>,
    complete: bool,
    listed: usize,
}

impl Inputs<'_> {
    fn collect(&mut self) {
        let mut done = BTreeSet::new();
        let mut pending = BTreeSet::from([String::new()]);
        // Yarn lets a workspace package declare workspaces of its own.
        while let Some(dir) = pending.pop_first() {
            if done.insert(dir.clone()) {
                for pattern in self.package(&dir) {
                    self.expand_pattern(&dir, &pattern, &mut pending);
                }
            }
        }
    }

    /// Records the files of one package and returns the workspace patterns it declares.
    fn package(&mut self, dir: &str) -> Vec<String> {
        let Some(path) = self.directory(dir) else {
            return Vec::new();
        };
        // The file system decides whether a name exists: APFS and NTFS also open names that differ
        // in case, and APFS even some that differ in Unicode letters.
        let present = |name: &&str| {
            let found = fs::symlink_metadata(path.join(name));
            // A parent of the name can also be a plain file.
            !matches!(found, Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory))
        };
        // A folder without a manifest is not a package. The root always counts.
        if !dir.is_empty() && !MANIFESTS.iter().any(|name| present(&name)) {
            return Vec::new();
        }

        self.complete &= !OPEN_ENDED_CONFIGS.iter().any(|name| present(&name));

        let reads_env = self.manager == PackageManager::Bun && dir.is_empty();
        let bun_env = if reads_env { BUN_ENV } else { &[] };
        let known = [MANIFESTS, CONFIGS, LOCKS, bun_env].into_iter().flatten().copied();
        let mut patterns = Vec::new();
        for name in known.filter(present) {
            let relative = join(dir, name);
            let path = scoped_entry(self.root, &relative).ok();
            let Some((path, digest)) = path.and_then(|path| digest(&path).map(|digest| (path, digest)))
            else {
                self.complete = false;
                continue;
            };
            self.files.insert((relative, digest));

            let declared = if MANIFESTS.contains(&name) {
                manifest_patterns(&path, name)
            } else if dir.is_empty() && name == PNPM_WORKSPACE {
                pnpm_patterns(&path)
            } else {
                Some(Vec::new())
            };
            match declared {
                Some(declared) => patterns.extend(declared),
                None => self.complete = false,
            }
        }
        patterns
    }

    /// `None` when nothing is there, or when it cannot be verified.
    fn directory(&mut self, relative: &str) -> Option<PathBuf> {
        match scoped_entry(self.root, relative) {
            Ok(path) => path.is_dir().then_some(path),
            Err(_) => {
                self.complete = false;
                None
            }
        }
    }

    fn expand_pattern(&mut self, dir: &str, pattern: &str, found: &mut BTreeSet<String>) {
        if let Some(excluded) = pattern.strip_prefix('!') {
            // Excluded packages are hashed anyway. `!!x` and `!(x)` include folders instead.
            self.complete &= !excluded.starts_with(['!', '(']);
            return;
        }
        let segments: Vec<&str> = pattern
            .split('/')
            .filter(|segment| !matches!(*segment, "" | "."))
            .collect();
        // `subdirectories` skips hidden folders, which these globs can match.
        let hidden = pattern.contains(GLOB)
            && segments.iter().any(|segment| {
                segment.starts_with('.')
                    || ["{.", ",.", "(.", "|.", "[."].iter().any(|dot| segment.contains(dot))
            });
        if hidden
            || pattern.starts_with('/')
            || pattern.contains('\\')
            || segments.contains(&"..")
        {
            self.complete = false;
            return;
        }
        self.expand(dir, &segments, found);
    }

    /// Adds every folder the pattern could match. It is wider than the real glob on purpose: an
    /// extra package only costs a confirmation, while a missed one could run unapproved scripts.
    fn expand(&mut self, dir: &str, segments: &[&str], found: &mut BTreeSet<String>) {
        let Some((first, rest)) = segments.split_first() else {
            found.insert(dir.to_owned());
            return;
        };
        if !first.contains(GLOB) {
            let next = join(dir, first);
            if self.directory(&next).is_some() {
                self.expand(&next, rest, found);
            }
            return;
        }
        // Braces and groups may contain `/`, so they can also match at any depth.
        let any_depth = first.contains("**") || segments.iter().any(|s| s.contains(['[', '{', '(']));
        if any_depth {
            found.insert(dir.to_owned());
        }
        for child in self.subdirectories(dir) {
            self.expand(&child, if any_depth { segments } else { rest }, found);
        }
    }

    fn subdirectories(&mut self, dir: &str) -> Vec<String> {
        let mut children = Vec::new();
        let Some(path) = self.directory(dir) else {
            return children;
        };
        let Ok(entries) = fs::read_dir(path) else {
            self.complete = false;
            return children;
        };
        for entry in entries {
            self.listed += 1;
            let (true, Ok(entry)) = (self.listed <= MAX_ENTRIES, entry) else {
                self.complete = false;
                return children;
            };
            let name = entry.file_name();
            // Globs skip hidden folders. `expand_pattern` refuses the ones that do not.
            if name == "node_modules" || name.as_encoded_bytes().starts_with(b".") {
                continue;
            }
            match (entry.file_type(), name.to_str()) {
                (Ok(kind), Some(name)) if kind.is_dir() => children.push(join(dir, name)),
                (Ok(kind), _) if kind.is_file() => {}
                // Package managers may follow a linked folder, which stays outside this check.
                _ => self.complete &= !entry.path().is_dir(),
            }
        }
        children
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_owned()
    } else {
        format!("{dir}/{name}")
    }
}

/// Whether the package may come from a local folder or tarball. Follows how npm reads a spec.
fn is_local_spec(spec: &str) -> bool {
    let spec = spec.trim().to_ascii_lowercase();
    let source = spec.split('#').next().unwrap_or_default();
    if let Some((protocol, _)) = source.split_once(':') {
        return !KNOWN_PROTOCOLS.contains(&protocol);
    }
    if source.starts_with('.')
        || source.contains('\\')
        || [".tgz", ".tar.gz", ".tar"].iter().any(|end| source.ends_with(end))
    {
        return true;
    }
    // `owner/repo` is a GitHub repository. Any other path is a folder.
    let part = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
    };
    match source.split_once('/') {
        Some((owner, repo)) => !part(owner) || !part(repo),
        None => false,
    }
}

fn has_local_spec(value: &Value) -> bool {
    match value {
        Value::String(spec) => is_local_spec(spec),
        Value::Object(entries) => entries.values().any(has_local_spec),
        _ => false,
    }
}

/// Workspace patterns of a manifest, `None` when it may run something this module cannot see.
fn manifest_patterns(path: &Path, name: &str) -> Option<Vec<String>> {
    if name != "package.json" {
        return None;
    }
    let manifest: Value = serde_json::from_str(&read_limited(path).ok()?).ok()?;
    let groups = [
        &manifest["dependencies"],
        &manifest["devDependencies"],
        &manifest["optionalDependencies"],
        &manifest["peerDependencies"],
        &manifest["overrides"],
        &manifest["resolutions"],
        &manifest["pnpm"]["overrides"],
    ];
    if groups.into_iter().any(has_local_spec) {
        return None;
    }
    let workspaces = match &manifest["workspaces"] {
        Value::Object(options) => options.get("packages").unwrap_or(&Value::Null),
        other => other,
    };
    match workspaces {
        Value::Null => Some(Vec::new()),
        Value::Array(items) => items
            .iter()
            .map(|item| item.as_str().map(|pattern| pattern.trim().to_owned()))
            .collect(),
        _ => None,
    }
}

/// Reads only the plain block list that pnpm documents. Any other notation is `None`.
fn pnpm_patterns(path: &Path) -> Option<Vec<String>> {
    let text = read_limited(path).ok()?.replace("\r\n", "\n");
    // YAML parsers end lines at characters that `str::lines` ignores, which could hide a key.
    if text.contains(['\r', '\u{85}', '\u{2028}', '\u{2029}']) {
        return None;
    }
    let unquoted = |value: &str| value.trim().trim_matches(['"', '\'']).to_owned();
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
        .collect();
    // Overrides and catalogs can also point at local files.
    let local = lines
        .iter()
        .filter(|line| !line.trim_start().starts_with('-'))
        .any(|line| {
            let line = line.split(" #").next().unwrap_or_default().to_ascii_lowercase();
            ["file:", "link:", "portal:", "./"].iter().any(|mark| line.contains(mark))
                || line
                    .split_once(": ")
                    .is_some_and(|(_, value)| is_local_spec(&unquoted(value)))
        });
    if local {
        return None;
    }

    // pnpm 10 and later also use this file for settings alone, and then install only the root.
    // A mention that is not the plain key below could be another way of writing it.
    if !lines.iter().any(|line| line.contains('\\') || line.contains("packages")) {
        return Some(Vec::new());
    }
    let mut lines = lines.into_iter();
    let inline = lines.find_map(|line| {
        let (key, value) = line.split_once(':')?;
        let top_level = !key.starts_with([' ', '\t']);
        (top_level && unquoted(key) == "packages").then_some(value)
    })?;
    if !inline.trim().is_empty() && !inline.trim().starts_with('#') {
        return None;
    }
    let mut patterns = Vec::new();
    for line in lines {
        let Some(item) = line.trim_start().strip_prefix('-') else {
            if line.starts_with([' ', '\t']) {
                return None;
            }
            break;
        };
        let item = item.split(" #").next().unwrap_or_default().trim();
        let plain = match item.chars().next()? {
            quote @ ('"' | '\'') => item.strip_prefix(quote)?.strip_suffix(quote)?,
            '*' | '&' | '!' | '|' | '>' | '{' | '[' => return None,
            _ => item,
        };
        if plain.contains(['"', '\'']) {
            return None;
        }
        patterns.push(plain.to_owned());
    }
    Some(patterns)
}
