//! Downloadable tool packs: list, install (with progress), cancel and remove.
//!
//! Privacy: this is the only part of the app that uses the network, and only when the user
//! clicks Install. It downloads a pinned file from the tool's official publisher and
//! checks its SHA-256 before using it. Nothing about the user or their files is sent.

use crate::engines::{self, offline, path_in_pack};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

enum Format {
    /// A zip holding one executable at its top level; it goes into `bin/`.
    ZipBinary(&'static str),
    /// A disk image holding an app bundle, copied out whole.
    DmgApp(&'static str),
}

struct PackSpec {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    unlocks: &'static str,
    version: &'static str,
    url: &'static str,
    sha256: &'static str,
    download_bytes: u64,
    format: Format,
    /// Tool that must exist and run for the pack to count as installed.
    tool: &'static str,
}

const PACKS: &[PackSpec] = &[
    PackSpec {
        id: "media",
        name: "Media pack",
        description: "FFmpeg 9.1, the industry-standard audio and video engine",
        unlocks: "Video, MP3, FLAC, OGG, GIF and WebP",
        version: "9.1",
        // Signed Apple Silicon build from Martin Riedl's FFmpeg build server.
        url: "https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/ffmpeg.zip",
        sha256: "1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1",
        download_bytes: 28_623_086,
        format: Format::ZipBinary("ffmpeg"),
        tool: "ffmpeg",
    },
    PackSpec {
        id: "office",
        name: "Office pack",
        description: "LibreOffice 26.8.3, for Word, Excel and PowerPoint files",
        unlocks: "DOCX, XLSX, PPTX, Pages, Numbers and Keynote ↔ PDF",
        version: "26.8.3",
        url: "https://download.documentfoundation.org/libreoffice/stable/26.8.3/mac/aarch64/LibreOffice_26.8.3_MacOS_aarch64.dmg",
        sha256: "66524a2350123ab7dfd48c76be86f3e8e371fb2e2acb606cd0e734e9aa455454",
        download_bytes: 300_731_117,
        format: Format::DmgApp("LibreOffice.app"),
        tool: "soffice",
    },
];

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackStatus {
    id: &'static str,
    name: &'static str,
    description: &'static str,
    unlocks: &'static str,
    version: &'static str,
    download_bytes: u64,
    installed: bool,
    /// Provided by an app the user installed themselves (e.g. /Applications/LibreOffice.app).
    external: bool,
    disk_bytes: u64,
    installing: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Progress {
    id: String,
    phase: &'static str, // downloading | verifying | installing
    done: u64,
    total: u64,
}

/// Installs in progress, with their cancel flags.
static INSTALLING: Mutex<Option<HashMap<String, Arc<AtomicBool>>>> = Mutex::new(None);

fn installing() -> std::sync::MutexGuard<'static, Option<HashMap<String, Arc<AtomicBool>>>> {
    INSTALLING.lock().unwrap_or_else(|e| e.into_inner())
}

fn root() -> Result<&'static PathBuf, String> {
    engines::pack_root().ok_or_else(|| "The packs folder isn't available.".to_string())
}

fn spec(id: &str) -> Result<&'static PackSpec, String> {
    PACKS.iter().find(|p| p.id == id).ok_or_else(|| format!("Unknown pack: {id}"))
}

fn dir_size(p: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(p) else { return 0 };
    if !meta.is_dir() {
        return meta.len();
    }
    fs::read_dir(p)
        .map(|rd| rd.flatten().map(|e| dir_size(&e.path())).sum())
        .unwrap_or(0)
}

pub fn list() -> Vec<PackStatus> {
    let busy = installing();
    PACKS
        .iter()
        .map(|p| {
            let dir = engines::pack_root().map(|r| r.join(p.id));
            let ours = dir.as_ref().is_some_and(|d| engines::is_executable(&path_in_pack(d, p.tool)));
            let external = !ours && p.tool == "soffice" && engines::external_soffice().is_some();
            PackStatus {
                id: p.id,
                name: p.name,
                description: p.description,
                unlocks: p.unlocks,
                version: p.version,
                download_bytes: p.download_bytes,
                installed: ours || external,
                external,
                disk_bytes: if ours { dir.as_deref().map(dir_size).unwrap_or(0) } else { 0 },
                installing: busy.as_ref().is_some_and(|m| m.contains_key(p.id)),
            }
        })
        .collect()
}

pub fn cancel(id: &str) {
    if let Some(flag) = installing().as_ref().and_then(|m| m.get(id)) {
        flag.store(true, Ordering::SeqCst);
    }
}

pub fn remove(id: &str) -> Result<(), String> {
    spec(id)?;
    let dir = root()?.join(id);
    if dir.exists() {
        fs::remove_dir_all(&dir).map_err(|e| format!("Couldn't remove the pack: {e}"))?;
    }
    Ok(())
}

pub fn install(app: &AppHandle, id: &str) -> Result<(), String> {
    let spec = spec(id)?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut guard = installing();
        let map = guard.get_or_insert_with(HashMap::new);
        if map.contains_key(id) {
            return Err("This pack is already being installed.".into());
        }
        map.insert(id.to_string(), cancel.clone());
    }
    let result = install_inner(app, spec, &cancel);
    if let Some(m) = installing().as_mut() {
        m.remove(id);
    }
    result
}

fn emit(app: &AppHandle, id: &str, phase: &'static str, done: u64, total: u64) {
    let _ = app.emit("pack-progress", Progress { id: id.to_string(), phase, done, total });
}

fn install_inner(app: &AppHandle, spec: &PackSpec, cancel: &AtomicBool) -> Result<(), String> {
    let root = root()?;
    let downloads = root.join(".downloads");
    fs::create_dir_all(&downloads).map_err(|e| format!("Couldn't create the packs folder: {e}"))?;
    let part = downloads.join(format!("{}.part", spec.id));
    let staging = root.join(format!(".staging-{}", spec.id));
    let _ = fs::remove_file(&part);
    let _ = fs::remove_dir_all(&staging);

    let cleanup = || {
        let _ = fs::remove_file(&part);
        for i in 0..CHUNKS {
            let _ = fs::remove_file(part.with_extension(format!("part{i}")));
        }
        let _ = fs::remove_dir_all(&staging);
    };
    let result = (|| {
        download(app, spec, &part, cancel)?;
        if cancel.load(Ordering::SeqCst) {
            return Err("Cancelled".to_string());
        }
        emit(app, spec.id, "verifying", 0, spec.download_bytes);
        verify(&part, spec.sha256)?;

        emit(app, spec.id, "installing", 0, spec.download_bytes);
        fs::create_dir_all(&staging).map_err(|e| format!("Couldn't prepare the install: {e}"))?;
        match spec.format {
            Format::ZipBinary(exe) => unpack_zip(&part, &staging, exe)?,
            Format::DmgApp(app_name) => unpack_dmg(&part, &staging, app_name)?,
        }
        check_runs(&staging, spec.tool)?;

        let dest = root.join(spec.id);
        if dest.exists() {
            fs::remove_dir_all(&dest).map_err(|e| format!("Couldn't replace the old pack: {e}"))?;
        }
        fs::rename(&staging, &dest).map_err(|e| format!("Couldn't finish installing: {e}"))?;
        Ok(())
    })();
    cleanup();
    result
}

/// Parallel connections per download. Some servers cap speed per connection; splitting the
/// file into byte ranges made the FFmpeg download about 7x faster in testing.
const CHUNKS: u64 = 6;

fn curl() -> Command {
    // System curl: no networking code is compiled into the app itself.
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args(["--fail", "--location", "--silent", "--show-error", "--retry", "3", "--connect-timeout", "20"])
        .args(["--proto", "=https", "--proto-redir", "=https", "--user-agent", "Easy2File"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    cmd
}

fn download(app: &AppHandle, spec: &PackSpec, part: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let total = spec.download_bytes;
    let n = if total > 8_000_000 { CHUNKS } else { 1 };
    let size = total.div_ceil(n);
    let ranges: Vec<(u64, u64)> = (0..n)
        .map(|i| (i * size, ((i + 1) * size).min(total) - 1))
        .filter(|(a, b)| a <= b)
        .collect();
    let pieces: Vec<PathBuf> = (0..ranges.len()).map(|i| part.with_extension(format!("part{i}"))).collect();
    let remove_pieces = || pieces.iter().for_each(|p| drop(fs::remove_file(p)));

    let mut children = Vec::new();
    for ((a, b), piece) in ranges.iter().zip(&pieces) {
        let mut cmd = curl();
        if ranges.len() > 1 {
            cmd.arg("--range").arg(format!("{a}-{b}"));
        }
        let child = cmd
            .arg("--output")
            .arg(piece)
            .arg(spec.url)
            .spawn()
            .map_err(|e| format!("Couldn't start the download: {e}"))?;
        children.push(Some(child));
    }

    let mut failed: Option<String> = None;
    loop {
        if cancel.load(Ordering::SeqCst) {
            for c in children.iter_mut().flatten() {
                let _ = c.kill();
                let _ = c.wait();
            }
            remove_pieces();
            return Err("Cancelled".into());
        }
        for slot in children.iter_mut() {
            let Some(c) = slot else { continue };
            match c.try_wait() {
                Ok(Some(status)) => {
                    if !status.success() && failed.is_none() {
                        let mut err = String::new();
                        if let Some(mut e) = c.stderr.take() {
                            let _ = e.read_to_string(&mut err);
                        }
                        failed = Some(err);
                    }
                    *slot = None;
                }
                Ok(None) => {}
                Err(e) => failed = Some(e.to_string()),
            }
        }
        let done: u64 = pieces.iter().map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0)).sum();
        emit(app, spec.id, "downloading", done.min(total), total);
        if failed.is_some() || children.iter().all(Option::is_none) {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }

    if let Some(err) = failed {
        for c in children.iter_mut().flatten() {
            let _ = c.kill();
            let _ = c.wait();
        }
        remove_pieces();
        let hint = if err.contains("resolve") || err.contains("connect") {
            "Check your internet connection and try again."
        } else {
            "Please try again in a moment."
        };
        return Err(format!("The download didn't finish. {hint}"));
    }

    // Each piece must be exactly its byte range. A server that ignores ranges would send the
    // whole file for every piece; fall back to one plain download in that case.
    let exact = ranges
        .iter()
        .zip(&pieces)
        .all(|((a, b), p)| fs::metadata(p).map(|m| m.len()).ok() == Some(b - a + 1));
    if !exact {
        remove_pieces();
        if ranges.len() > 1 {
            return download_single(app, spec, part, cancel);
        }
        return Err("The download was incomplete. Please try again.".into());
    }

    // Join the pieces in order.
    let mut out = fs::File::create(part).map_err(|e| format!("Couldn't save the download: {e}"))?;
    for p in &pieces {
        let mut f = fs::File::open(p).map_err(|e| format!("Couldn't read the download: {e}"))?;
        std::io::copy(&mut f, &mut out).map_err(|e| format!("Couldn't save the download: {e}"))?;
    }
    remove_pieces();
    emit(app, spec.id, "downloading", total, total);
    Ok(())
}

/// One connection, for servers that don't support byte ranges.
fn download_single(app: &AppHandle, spec: &PackSpec, part: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let mut child = curl()
        .arg("--output")
        .arg(part)
        .arg(spec.url)
        .spawn()
        .map_err(|e| format!("Couldn't start the download: {e}"))?;
    loop {
        if cancel.load(Ordering::SeqCst) {
            let _ = child.kill();
            let _ = child.wait();
            return Err("Cancelled".into());
        }
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err("The download didn't finish. Please try again in a moment.".into()),
            Ok(None) => {
                let done = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
                emit(app, spec.id, "downloading", done.min(spec.download_bytes), spec.download_bytes);
                std::thread::sleep(Duration::from_millis(200));
            }
            Err(e) => return Err(format!("The download failed: {e}")),
        }
    }
}

fn verify(file: &Path, expected: &str) -> Result<(), String> {
    let mut f = fs::File::open(file).map_err(|e| format!("Couldn't read the download: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("Couldn't read the download: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    let actual: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected {
        return Err("The download was damaged or changed, so it wasn't installed. Please try again.".into());
    }
    Ok(())
}

fn unpack_zip(zip: &Path, staging: &Path, exe: &str) -> Result<(), String> {
    let bin = staging.join("bin");
    fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let ok = Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(zip)
        .arg(&bin)
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let exe_path = bin.join(exe);
    if !ok || !exe_path.is_file() {
        return Err("The pack couldn't be unpacked.".into());
    }
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&exe_path, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())
}

fn unpack_dmg(dmg: &Path, staging: &Path, app_name: &str) -> Result<(), String> {
    let mount = staging.join(".mount");
    fs::create_dir_all(&mount).map_err(|e| e.to_string())?;
    let attached = Command::new("/usr/bin/hdiutil")
        .args(["attach", "-nobrowse", "-readonly", "-noautoopen", "-mountpoint"])
        .arg(&mount)
        .arg(dmg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !attached {
        return Err("The pack's disk image couldn't be opened.".into());
    }
    let copied = Command::new("/usr/bin/ditto")
        .arg(mount.join(app_name))
        .arg(staging.join(app_name))
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    let _ = Command::new("/usr/bin/hdiutil").args(["detach", "-force"]).arg(&mount).status();
    let _ = fs::remove_dir(&mount);
    if !copied {
        return Err("The pack couldn't be copied out of its disk image.".into());
    }
    Ok(())
}

/// Make sure the installed tool actually starts on this Mac before we switch to it.
fn check_runs(staging: &Path, tool: &str) -> Result<(), String> {
    let exe = path_in_pack(staging, tool);
    if !engines::is_executable(&exe) {
        return Err("The pack is missing its program.".into());
    }
    let arg = if tool == "soffice" { "--version" } else { "-version" };
    let ok = offline(&exe)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        return Err("The pack was downloaded but doesn't run on this Mac.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_pinned_and_https() {
        for p in PACKS {
            assert!(p.url.starts_with("https://"), "{} must use HTTPS", p.id);
            assert_eq!(p.sha256.len(), 64, "{} needs a SHA-256", p.id);
            assert!(p.download_bytes > 0);
        }
    }

    #[test]
    fn checksum_mismatch_is_rejected() {
        let f = std::env::temp_dir().join(format!("e2f-sum-{}", std::process::id()));
        fs::write(&f, b"hello").unwrap();
        let good = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        assert!(verify(&f, good).is_ok());
        assert!(verify(&f, &"0".repeat(64)).is_err());
        fs::remove_file(&f).unwrap();
    }
}
