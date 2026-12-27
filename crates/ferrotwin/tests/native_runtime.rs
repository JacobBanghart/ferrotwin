//! docs/versioning.md promises a capability's adapter part of the native runtime: what a
//! capability here uses must be in that promise, so a new use is a decision and not a surprise.
//! Kotlin by its imports of `dev.ferrotwin.runtime`; Swift, which shares the app's one module with the
//! runtime and imports nothing, by the runtime's top-level names it mentions.

use std::path::{Path, PathBuf};

fn files(dir: &Path, extension: &str, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, extension, out);
        } else if path.extension().is_some_and(|e| e == extension) {
            out.push(path);
        }
    }
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The native runtime's row of docs/versioning.md, its first cell.
fn promised() -> String {
    let versioning = std::fs::read_to_string(root().join("docs/versioning.md")).unwrap();
    let promise = versioning.lines().find(|l| l.starts_with("| **The native runtime")).expect("the native runtime's row");
    promise.split('|').nth(1).unwrap().to_owned()
}

/// Every capability's `<crate>/<platform dir>/…<extension>` (not the runtime's own), whatever folder
/// under it: a feature's Kotlin has its own.
fn adapters(dir: &str, extension: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(root().join("crates")).unwrap() {
        let crate_dir = entry.unwrap().path();
        let sources = crate_dir.join(dir);
        if crate_dir.file_name().is_some_and(|n| n == "ferrotwin") || !sources.is_dir() {
            continue;
        }
        files(&sources, extension, &mut out);
    }
    out
}

#[test]
fn the_adapters_use_only_what_the_versioning_doc_promises() {
    let promised = promised();
    let mut used = Vec::new();
    for file in adapters("android", "kt") {
        let source = std::fs::read_to_string(&file).unwrap();
        let names = source.lines().filter_map(|l| l.strip_prefix("import dev.ferrotwin.runtime."));
        used.extend(names.map(str::to_owned));
        used.extend(source.match_indices("TwinRuntime.").map(|(at, m)| {
            let member: String = source[at + m.len()..].chars().take_while(|c| c.is_alphanumeric()).collect();
            format!("TwinRuntime.{member}")
        }));
    }
    used.sort();
    used.dedup();
    assert!(used.iter().any(|name| name == "TwinResult"), "no adapter was read: {used:?}");
    for name in used {
        assert!(promised.contains(&format!("`{name}`")) || name == "TwinRuntime", "an adapter uses `{name}`: add it to docs/versioning.md's row, or don't");
    }
}

/// The runtime's top-level Swift names: its types and free functions.
fn swift_runtime_names() -> Vec<String> {
    let mut names = Vec::new();
    for file in std::fs::read_dir(root().join("crates/ferrotwin/ios")).unwrap() {
        let source = std::fs::read_to_string(file.unwrap().path()).unwrap();
        // Top level: not indented. Attributes and modifiers come before the keyword.
        for line in source.lines().filter(|l| !l.starts_with(char::is_whitespace)) {
            let mut words = line.split_whitespace().skip_while(|w| w.starts_with('@') || ["public", "internal", "final", "open"].contains(w));
            if let (Some("class" | "struct" | "enum" | "protocol" | "actor" | "func"), Some(name)) = (words.next(), words.next()) {
                names.push(name.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect());
            }
        }
    }
    names
}

#[test]
fn the_swift_adapters_use_only_what_the_versioning_doc_promises() {
    let promised = promised();
    let (_, ios) = promised.split_once("iOS's").expect("an iOS part in the native runtime's row");
    let runtime = swift_runtime_names();
    assert!(runtime.iter().any(|n| n == "TwinStart"), "the runtime's Swift wasn't read: {runtime:?}");
    let mut used = Vec::new();
    let mut read = 0;
    for file in adapters("ios", "swift") {
        read += 1;
        let source = std::fs::read_to_string(&file).unwrap();
        for name in &runtime {
            for (at, _) in source.match_indices(name.as_str()) {
                let before = source[..at].chars().next_back();
                let after = &source[at + name.len()..];
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_') || after.starts_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let member: String = after.strip_prefix('.').map(|m| m.chars().take_while(|c| c.is_alphanumeric()).collect()).unwrap_or_default();
                used.push(if member.is_empty() { name.clone() } else { format!("{name}.{member}") });
            }
        }
    }
    assert!(read >= 7, "the capabilities' Swift wasn't read ({read} files)");
    used.sort();
    used.dedup();
    assert!(used.iter().any(|n| n == "TwinStart.post"), "TwinPostHog.swift's TwinStart.post wasn't seen: {used:?}");
    for name in used {
        assert!(ios.contains(&format!("`{name}`")), "a Swift adapter uses the runtime's `{name}`: add it to docs/versioning.md's row, or don't");
    }
}
