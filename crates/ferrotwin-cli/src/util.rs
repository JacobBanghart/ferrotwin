//! Files and commands.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Writes only when the content changed, so Gradle and Xcode don't redo work for nothing.
pub fn write(path: &Path, content: impl AsRef<[u8]>) -> Result<(), String> {
    let content = content.as_ref();
    if std::fs::read(path).is_ok_and(|old| old == content) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(path, content).map_err(|e| format!("{}: {e}", path.display()))
}

/// Makes `dst` hold exactly the files of `src` (missing `src`: nothing).
pub fn mirror(src: &Path, dst: &Path) -> Result<(), String> {
    mirror_except(src, dst, &[])
}

/// [`mirror`], leaving out the files at `skip` (paths relative to `src`).
pub fn mirror_except(src: &Path, dst: &Path, skip: &[&str]) -> Result<(), String> {
    let mut wanted = Vec::new();
    if src.is_dir() {
        files(src, &mut wanted).map_err(|e| format!("{}: {e}", src.display()))?;
    }
    let wanted: Vec<(PathBuf, PathBuf)> = wanted.into_iter().map(|file| (file.strip_prefix(src).unwrap().to_path_buf(), file)).collect();
    mirror_files(wanted.into_iter().filter(|(relative, _)| !skip.iter().any(|s| relative == Path::new(s))).collect(), dst)
}

/// Makes `dst` hold exactly the files of every one of `srcs` (a missing one: nothing); the same file in
/// two of them is an error.
pub fn mirror_all(srcs: &[PathBuf], dst: &Path) -> Result<(), String> {
    let mut wanted: Vec<(PathBuf, PathBuf)> = Vec::new();
    for src in srcs.iter().filter(|src| src.is_dir()) {
        let mut found = Vec::new();
        files(src, &mut found).map_err(|e| format!("{}: {e}", src.display()))?;
        for file in found {
            let relative = file.strip_prefix(src).unwrap().to_path_buf();
            if let Some((_, other)) = wanted.iter().find(|(r, _)| *r == relative) {
                return Err(format!("{} and {}: one of them, or another name", other.display(), file.display()));
            }
            wanted.push((relative, file));
        }
    }
    mirror_files(wanted, dst)
}

/// Makes `dst` hold exactly `wanted`: each a path in it, and the file to copy there.
fn mirror_files(wanted: Vec<(PathBuf, PathBuf)>, dst: &Path) -> Result<(), String> {
    for (relative, file) in &wanted {
        let content = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        write(&dst.join(relative), content)?;
    }
    let mut existing = Vec::new();
    if dst.is_dir() {
        files(dst, &mut existing).map_err(|e| format!("{}: {e}", dst.display()))?;
    }
    for file in existing {
        if !wanted.iter().any(|(relative, _)| relative == file.strip_prefix(dst).unwrap()) {
            std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        }
    }
    Ok(())
}

pub fn files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            files(&path, out)?;
        } else {
            out.push(path);
        }
    }
    Ok(())
}

pub fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut all = Vec::new();
    files(dir, &mut all)?;
    out.extend(all.into_iter().filter(|p| p.extension().is_some_and(|e| e == "rs")));
    Ok(())
}

/// Runs a command at low priority (builds share the machine), failing with its output.
pub fn run(dir: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    run_with(dir, program, args, &[])
}

/// [run], with these environment variables set.
pub fn run_with(dir: &Path, program: &str, args: &[&str], env: &[(&str, &std::ffi::OsStr)]) -> Result<(), String> {
    eprintln!("ferrotwin: {program} {}", args.join(" "));
    let status = Command::new("nice")
        .args(["-n", "10", program])
        .args(args)
        .envs(env.iter().copied())
        .current_dir(dir)
        .status()
        .map_err(|e| format!("{program}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{program} {} failed ({status})", args.join(" "))) }
}

/// A Kotlin string literal.
pub fn kotlin_str(value: &str) -> String {
    let mut out = String::from("\"");
    for c in value.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Text for an XML attribute or element.
pub fn xml(value: &str) -> String {
    value.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::{mirror_all, mirror_except, write};

    /// Several folders into one: what an earlier set left goes, and two that have one file can't be.
    #[test]
    fn mirror_all_holds_the_folders_together() {
        let root = std::env::temp_dir().join(format!("ferrotwin-mirror-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (own, on, off, dst) = (root.join("kotlin"), root.join("kotlin-x"), root.join("kotlin-no-x"), root.join("module"));
        write(&own.join("dev/Twin.kt"), "own").unwrap();
        write(&on.join("dev/X.kt"), "on").unwrap();
        write(&on.join("dev/More.kt"), "more").unwrap();
        write(&off.join("dev/X.kt"), "off").unwrap();
        mirror_all(&[own.clone(), on.clone()], &dst).unwrap();
        assert!(dst.join("dev/Twin.kt").is_file() && dst.join("dev/More.kt").is_file());
        mirror_all(&[own.clone(), off, root.join("missing")], &dst).unwrap();
        assert_eq!(std::fs::read_to_string(dst.join("dev/X.kt")).unwrap(), "off");
        assert!(dst.join("dev/Twin.kt").is_file() && !dst.join("dev/More.kt").exists());
        write(&on.join("dev/Twin.kt"), "again").unwrap();
        assert!(mirror_all(&[own, on], &dst).unwrap_err().contains("Twin.kt and "));
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// A capability's Info.plist fragment isn't copied with its Swift, and one copied before goes.
    #[test]
    fn mirror_except_leaves_the_skipped_file_out() {
        let root = std::env::temp_dir().join(format!("ferrotwin-mirror-{}", std::process::id()));
        let (src, dst) = (root.join("ios"), root.join("Sources"));
        write(&src.join("TwinX.swift"), "// x").unwrap();
        write(&src.join("Info.plist"), "<plist/>").unwrap();
        write(&dst.join("Info.plist"), "<plist/>").unwrap();
        mirror_except(&src, &dst, &["Info.plist"]).unwrap();
        assert!(dst.join("TwinX.swift").is_file());
        assert!(!dst.join("Info.plist").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}
