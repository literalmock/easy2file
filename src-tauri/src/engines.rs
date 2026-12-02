//! Finds the external tools conversions need, and runs them with networking blocked.
//!
//! In the shipped app, tools come only from:
//! 1. Our own packs folder (Application Support/…/packs/<pack>/…), installed from inside the app.
//! 2. LibreOffice.app in /Applications, if the user already has it (saves a 300 MB download).
//!
//! Homebrew and other system copies are deliberately ignored, so every user gets the same,
//! known-good tool versions. Tests can opt in to extra folders with `use_dirs_for_tests`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

static PACK_ROOT: OnceLock<PathBuf> = OnceLock::new();
static EXTRA_DIRS: OnceLock<Vec<PathBuf>> = OnceLock::new();

pub fn set_pack_root(root: PathBuf) {
    let _ = PACK_ROOT.set(root);
}

pub fn pack_root() -> Option<&'static PathBuf> {
    PACK_ROOT.get()
}

#[cfg(test)]
pub fn use_dirs_for_tests(dirs: &[&str]) {
    let _ = EXTRA_DIRS.set(dirs.iter().map(PathBuf::from).collect());
}

/// Where LibreOffice's command-line tool lives inside its app bundle.
pub const SOFFICE_IN_APP: &str = "LibreOffice.app/Contents/MacOS/soffice";

/// Which pack folder a tool is installed into.
pub fn pack_for_tool(tool: &str) -> &'static str {
    match tool {
        "soffice" => "office",
        _ => "media",
    }
}

/// Path a tool has inside its installed pack.
pub fn path_in_pack(pack_dir: &Path, tool: &str) -> PathBuf {
    if tool == "soffice" {
        pack_dir.join(SOFFICE_IN_APP)
    } else {
        pack_dir.join("bin").join(tool)
    }
}

/// LibreOffice installed by the user, outside our packs.
pub fn external_soffice() -> Option<PathBuf> {
    let mut places = vec![PathBuf::from("/Applications").join(SOFFICE_IN_APP)];
    if let Some(home) = std::env::var_os("HOME") {
        places.push(Path::new(&home).join("Applications").join(SOFFICE_IN_APP));
    }
    places.into_iter().find(|p| is_executable(p))
}

fn candidates(tool: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(root) = PACK_ROOT.get() {
        out.push(path_in_pack(&root.join(pack_for_tool(tool)), tool));
    }
    if let Some(dirs) = EXTRA_DIRS.get() {
        out.extend(dirs.iter().map(|d| d.join(tool)));
    }
    if tool == "soffice" {
        out.extend(external_soffice());
    }
    out
}

/// Absolute path of an installed tool.
pub fn find(tool: &str) -> Option<PathBuf> {
    candidates(tool).into_iter().find(|p| is_executable(p))
}

pub fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p)
        .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// macOS sandbox profile: everything allowed except networking (local Unix sockets stay
/// allowed, since some tools use them internally). Every converter runs inside it, so no
/// file content can leave the Mac even if a tool or a document tries to reach the internet.
const OFFLINE_PROFILE: &str =
    "(version 1)(allow default)(deny network*)(allow network* (remote unix-socket))";

/// A command for `program` that runs with networking blocked by the OS.
pub fn offline(program: impl AsRef<std::ffi::OsStr>) -> Command {
    let mut cmd = Command::new("/usr/bin/sandbox-exec");
    cmd.args(["-p", OFFLINE_PROFILE]).arg(program);
    cmd
}

/// Encoders compiled into the installed FFmpeg, cached until the binary changes.
pub fn ffmpeg_has_encoder(name: &str) -> bool {
    static CACHE: Mutex<Option<HashMap<(PathBuf, SystemTime), String>>> = Mutex::new(None);
    let Some(ff) = find("ffmpeg") else { return false };
    let Some(mtime) = std::fs::metadata(&ff).and_then(|m| m.modified()).ok() else { return false };
    let key = (ff.clone(), mtime);

    let mut guard = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = guard.get_or_insert_with(HashMap::new);
    let list = cache.entry(key).or_insert_with(|| {
        offline(&ff)
            .args(["-hide_banner", "-encoders"])
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
            .unwrap_or_default()
    });
    list.split_whitespace().any(|w| w == name)
}
