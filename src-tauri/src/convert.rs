//! Runs conversions, generates Quick Look thumbnails, and moves results.

use crate::engines::offline;
use crate::formats::{engine_for, kind_of, normalize_ext, targets_for, Engine, Kind, Quality, TargetInfo};
use base64::Engine as _;
use serde::Serialize;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub path: String,
    pub name: String,
    pub ext: String,
    pub size: u64,
    pub kind: Kind,
    pub kind_label: &'static str,
    pub targets: Vec<TargetInfo>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    pub path: String,
    pub size: u64,
}

pub fn inspect(path: &str) -> Option<FileInfo> {
    let p = Path::new(path);
    let meta = fs::metadata(p).ok()?;
    if !meta.is_file() {
        return None;
    }
    let ext = normalize_ext(p.extension().and_then(|e| e.to_str()).unwrap_or(""));
    let kind = kind_of(&ext);
    Some(FileInfo {
        path: path.to_string(),
        name: p.file_name()?.to_string_lossy().into_owned(),
        size: meta.len(),
        kind,
        kind_label: kind.label(),
        targets: targets_for(&ext),
        ext,
    })
}

/// "photo.jpg" next to the source; "photo 2.jpg", "photo 3.jpg"… if taken, like Finder.
fn unique_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..)
        .map(|n| dir.join(format!("{stem} {n}.{ext}")))
        .find(|p| !p.exists())
        .expect("unbounded range always finds a free name")
}

fn run(cmd: &mut Command, tool: &str) -> Result<(), String> {
    let out = cmd
        .output()
        .map_err(|e| format!("Couldn't start the {tool}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    let msg = String::from_utf8_lossy(&out.stderr);
    let msg = msg.trim();
    Err(if msg.is_empty() {
        format!("The {tool} couldn't convert this file.")
    } else {
        format!("The {tool} couldn't convert this file: {msg}")
    })
}

pub fn convert(path: &str, target: &str, q: Quality) -> Result<Output, String> {
    let src = Path::new(path);
    if !src.is_absolute() || !src.is_file() {
        return Err("This file no longer exists.".into());
    }
    let ext = normalize_ext(src.extension().and_then(|e| e.to_str()).unwrap_or(""));
    let engine = engine_for(&ext, target)
        .ok_or_else(|| format!("Can't convert .{ext} files to {}.", target.to_uppercase()))?;
    if !engine.available() {
        let pack = engine.pack().unwrap_or("required engine");
        return Err(format!("This conversion needs the {pack}, which isn't installed yet."));
    }

    let dir = src.parent().ok_or("This file has no folder.")?;
    let stem = src
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "converted".into());

    // PDF → images makes one file per page, so the result is a folder.
    let pages = engine == Engine::PdfKit && matches!(target, "jpg" | "png");
    let out = if pages {
        unique_dir(dir, &format!("{stem} pages"))
    } else {
        unique_path(dir, &stem, target)
    };

    let result = match engine {
        Engine::Sips => sips(src, target, &out, q),
        Engine::Textutil => run(
            offline("/usr/bin/textutil")
                .args(["-convert", target])
                .arg(src)
                .arg("-output")
                .arg(&out),
            "document converter",
        ),
        Engine::Afconvert => {
            let args: &[&str] = match target {
                "wav" => &["-f", "WAVE", "-d", "LEI16"],
                "aiff" => &["-f", "AIFF", "-d", "BEI16"],
                "m4a" => &["-f", "m4af", "-d", "aac", "-b", q.pick("128000", "192000", "256000")],
                _ => return Err("Unsupported audio format.".into()),
            };
            run(
                offline("/usr/bin/afconvert").args(args).arg(src).arg(&out),
                "audio converter",
            )
        }
        Engine::Ffmpeg => ffmpeg(src, target, &out, q),
        Engine::Webp => webp(src, &ext, &out, q),
        Engine::PdfKit => pdfkit(src, target, &out, &stem, q),
        Engine::LibreOffice => libreoffice(src, &ext, target, &out, &stem),
    };

    if let Err(e) = result {
        // Don't leave half-written results behind.
        let _ = if pages { fs::remove_dir_all(&out) } else { fs::remove_file(&out) };
        return Err(e);
    }
    let size = size_of(&out).ok_or("The converter finished but produced no file.")?;
    Ok(Output { path: out.to_string_lossy().into_owned(), size })
}

fn tool(name: &str) -> Result<PathBuf, String> {
    crate::engines::find(name).ok_or_else(|| format!("Couldn't find {name}."))
}

/// Size of a file, or the total size of the files in a folder.
fn size_of(p: &Path) -> Option<u64> {
    let meta = fs::metadata(p).ok()?;
    if meta.is_file() {
        return Some(meta.len());
    }
    let total: u64 = fs::read_dir(p).ok()?.flatten().filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum();
    (total > 0).then_some(total)
}

fn unique_dir(parent: &Path, name: &str) -> PathBuf {
    (1..)
        .map(|n| if n == 1 { parent.join(name) } else { parent.join(format!("{name} {n}")) })
        .find(|p| !p.exists())
        .expect("unbounded range always finds a free name")
}

/// A private scratch folder that is removed when dropped.
struct Scratch(PathBuf);
impl Scratch {
    fn new() -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        let p = std::env::temp_dir().join(format!("easy2file-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&p).map_err(|e| format!("Couldn't create a temporary folder: {e}"))?;
        Ok(Self(p))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    fs::copy(from, to).map_err(|e| format!("Couldn't save the result: {e}"))?;
    let _ = fs::remove_file(from);
    Ok(())
}

fn sips(src: &Path, target: &str, out: &Path, q: Quality) -> Result<(), String> {
    let format = if target == "jpg" { "jpeg" } else { target };
    let mut cmd = offline("/usr/bin/sips");
    cmd.args(["-s", "format", format]);
    if matches!(target, "jpg" | "heic") {
        cmd.args(["-s", "formatOptions", q.pick("60", "82", "95")]);
    }
    run(cmd.arg(src).arg("--out").arg(out), "image converter")
}

fn ffmpeg(src: &Path, target: &str, out: &Path, q: Quality) -> Result<(), String> {
    const EVEN: &str = "scale=trunc(iw/2)*2:trunc(ih/2)*2";
    // GIF: frame rate and max width grow with quality; never upscale.
    let gif = {
        let (fps, width) = q.pick((10, 480), (12, 640), (15, 960));
        format!("fps={fps},scale='min({width},iw)':-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse")
    };
    let h264 = |crf: &'static str| {
        vec!["-c:v", "libx264", "-preset", q.pick("veryfast", "medium", "slow"), "-crf", crf,
             "-pix_fmt", "yuv420p", "-vf", EVEN, "-c:a", "aac", "-b:a", q.pick("96k", "160k", "256k")]
    };
    let args: Vec<&str> = match target {
        "mp4" => [h264(q.pick("30", "23", "18")), vec!["-movflags", "+faststart"]].concat(),
        "mov" => h264(q.pick("28", "20", "16")),
        "webm" => vec!["-c:v", "libvpx-vp9", "-crf", q.pick("40", "33", "24"), "-b:v", "0", "-row-mt", "1",
                       "-deadline", "good", "-cpu-used", q.pick("6", "4", "2"),
                       "-c:a", "libopus", "-b:a", q.pick("64k", "128k", "192k")],
        "gif" => vec!["-an", "-vf", &gif, "-loop", "0"],
        "mp3" => match q {
            Quality::Ultra => vec!["-vn", "-c:a", "libmp3lame", "-b:a", "320k"],
            _ => vec!["-vn", "-c:a", "libmp3lame", "-q:a", q.pick("6", "2", "0")],
        },
        "m4a" => vec!["-vn", "-c:a", "aac", "-b:a", q.pick("128k", "192k", "256k")],
        "wav" => vec!["-vn", "-c:a", "pcm_s16le"],
        "aiff" => vec!["-vn", "-c:a", "pcm_s16be"],
        "flac" => vec!["-vn", "-c:a", "flac"],
        "ogg" => vec!["-vn", "-c:a", "libopus", "-b:a", q.pick("64k", "128k", "192k")],
        _ => return Err(format!("Unsupported media format: {target}")),
    };
    run(
        offline(tool("ffmpeg")?)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
            .arg(src)
            .args(&args)
            .arg(out),
        "media converter",
    )
}

fn webp(src: &Path, ext: &str, out: &Path, q: Quality) -> Result<(), String> {
    // Both encoders read PNG/JPEG/TIFF reliably; turn anything else (HEIC, GIF…) into PNG first.
    let scratch;
    let input = if matches!(ext, "png" | "jpg" | "tiff") {
        src.to_path_buf()
    } else {
        scratch = Scratch::new()?;
        let png = scratch.0.join("input.png");
        sips(src, "png", &png, q)?;
        png
    };
    let quality = q.pick("60", "82", "95");
    if let Some(cwebp) = crate::engines::find("cwebp") {
        return run(
            offline(cwebp).args(["-quiet", "-q", quality, "-metadata", "icc"]).arg(&input).arg("-o").arg(out),
            "WebP encoder",
        );
    }
    run(
        offline(tool("ffmpeg")?)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
            .arg(&input)
            .args(["-frames:v", "1", "-c:v", "libwebp", "-quality", quality, "-compression_level", "6"])
            .arg(out),
        "WebP encoder",
    )
}

/// The PDFKit helper script, written once to a temp file so osascript can run it.
fn pdf_script() -> Result<PathBuf, String> {
    const SCRIPT: &str = include_str!("../resources/pdf.js");
    let mut h = DefaultHasher::new();
    SCRIPT.hash(&mut h);
    let path = std::env::temp_dir().join(format!("easy2file-pdf-{:016x}.js", h.finish()));
    if !path.exists() {
        fs::write(&path, SCRIPT).map_err(|e| format!("Couldn't prepare the PDF tool: {e}"))?;
    }
    Ok(path)
}

fn pdfkit(src: &Path, target: &str, out: &Path, stem: &str, q: Quality) -> Result<(), String> {
    let mut cmd = offline("/usr/bin/osascript");
    cmd.args(["-l", "JavaScript"]).arg(pdf_script()?);
    match target {
        "txt" => cmd.arg("text").arg(src).arg(out),
        "jpg" | "png" => {
            fs::create_dir_all(out).map_err(|e| format!("Couldn't create the pages folder: {e}"))?;
            cmd.arg("pages")
                .arg(src)
                .arg(out)
                .arg(stem)
                .arg(target)
                .arg(q.pick("100", "150", "300"))
                .arg(q.pick("0.75", "0.9", "0.97"))
        }
        _ => return Err(format!("Unsupported PDF format: {target}")),
    };
    run(&mut cmd, "PDF tool")
}

fn libreoffice(src: &Path, ext: &str, target: &str, out: &Path, stem: &str) -> Result<(), String> {
    let scratch = Scratch::new()?;
    // A separate profile so this works even while the user has LibreOffice open.
    let profile = std::env::temp_dir().join("easy2file-libreoffice-profile");
    let mut cmd = offline(tool("soffice")?);
    cmd.arg(format!("-env:UserInstallation=file://{}", profile.display()))
        .args(["--headless", "--norestore", "--nologo"]);
    let filter = match (ext, target) {
        ("pdf", "docx") => {
            cmd.arg("--infilter=writer_pdf_import");
            "docx:MS Word 2007 XML".to_string()
        }
        _ => target.to_string(),
    };
    cmd.args(["--convert-to", &filter, "--outdir"]).arg(&scratch.0).arg(src);
    run(&mut cmd, "Office converter")?;

    // LibreOffice can exit successfully without writing anything, so check.
    let produced = scratch.0.join(format!("{stem}.{target}"));
    if !produced.exists() {
        return Err("The Office converter couldn't convert this file.".into());
    }
    move_file(&produced, out)
}

/// A Quick Look thumbnail as a PNG data URL, cached by path and modification time.
/// Videos Quick Look can't preview fall back to a frame grabbed with FFmpeg.
pub fn thumbnail(path: &str, cache_root: &Path) -> Option<String> {
    let src = Path::new(path);
    let meta = fs::metadata(src).ok()?;
    let ext = normalize_ext(src.extension().and_then(|e| e.to_str()).unwrap_or(""));
    if ext == "html" {
        return None; // previews could load remote images; stay fully offline
    }
    let mut h = DefaultHasher::new();
    path.hash(&mut h);
    meta.modified().ok()?.hash(&mut h);
    let dir = cache_root.join("thumbs").join(format!("{:016x}", h.finish()));
    let name = src.file_name()?.to_string_lossy().into_owned();
    let png = dir.join(format!("{name}.png"));

    if !png.exists() {
        fs::create_dir_all(&dir).ok()?;
        // Quick Look runs locally and can't be put in our sandbox (it has its own).
        let _ = Command::new("/usr/bin/qlmanage")
            .args(["-t", "-s", "512", "-o"])
            .arg(&dir)
            .arg(src)
            .output();
    }
    if !png.exists() && kind_of(&ext) == Kind::Video {
        if let Some(ff) = crate::engines::find("ffmpeg") {
            let _ = offline(ff)
                .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-ss", "1", "-i"])
                .arg(src)
                .args(["-frames:v", "1", "-vf", "scale='min(512,iw)':-2"])
                .arg(&png)
                .output();
        }
    }
    let bytes = fs::read(&png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    ))
}

/// Move converted files to the place the user picked with Save As.
/// One file: `dest` is the full new path. Several: `dest` is a folder.
pub fn move_outputs(paths: &[String], dest: &str) -> Result<Vec<String>, String> {
    let dest = Path::new(dest);
    let mut moved = Vec::with_capacity(paths.len());
    for p in paths {
        let from = Path::new(p);
        let to = if paths.len() == 1 && !dest.is_dir() {
            dest.to_path_buf()
        } else {
            let stem = from.file_stem().unwrap_or_default().to_string_lossy();
            let ext = from.extension().unwrap_or_default().to_string_lossy();
            unique_path(dest, &stem, &ext)
        };
        if to == from {
            moved.push(p.clone());
            continue;
        }
        if fs::rename(from, &to).is_err() {
            // Different volume: copy, then remove the original.
            fs::copy(from, &to).map_err(|e| format!("Couldn't save {}: {e}", to.display()))?;
            let _ = fs::remove_file(from);
        }
        moved.push(to.to_string_lossy().into_owned());
    }
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The app ignores Homebrew; tests use it so they don't need packs installed.
    fn tools() {
        crate::engines::use_dirs_for_tests(&["/opt/homebrew/bin", "/usr/local/bin"]);
    }

    #[test]
    fn unique_path_counts_up_like_finder() {
        let dir = std::env::temp_dir().join(format!("e2f-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(unique_path(&dir, "a", "txt"), dir.join("a.txt"));
        fs::write(dir.join("a.txt"), "").unwrap();
        fs::write(dir.join("a 2.txt"), "").unwrap();
        assert_eq!(unique_path(&dir, "a", "txt"), dir.join("a 3.txt"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn converters_have_no_network() {
        let out = offline("/usr/bin/curl")
            .args(["-sS", "-m", "5", "-o", "/dev/null", "https://example.com"])
            .output()
            .unwrap();
        assert!(!out.status.success(), "network should be blocked inside the sandbox");
    }

    #[test]
    fn textutil_round_trip() {
        let dir = std::env::temp_dir().join(format!("e2f-conv-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("note.txt");
        fs::write(&src, "Hello from Easy2File").unwrap();
        let out = convert(src.to_str().unwrap(), "docx", Quality::Good).unwrap();
        assert!(out.path.ends_with("note.docx"));
        assert!(out.size > 0);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_engines_explain_themselves() {
        tools();
        if Engine::LibreOffice.available() {
            return; // can't test the message on a machine that has LibreOffice
        }
        let dir = std::env::temp_dir().join(format!("e2f-pack-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("doc.docx");
        fs::write(&src, "x").unwrap();
        let err = convert(src.to_str().unwrap(), "pdf", Quality::Good).unwrap_err();
        assert!(err.contains("Office pack"), "{err}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn ffmpeg_audio_and_video() {
        tools();
        let Some(ff) = crate::engines::find("ffmpeg") else { return };
        let dir = std::env::temp_dir().join(format!("e2f-ff-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let clip = dir.join("clip.mov");
        let ok = Command::new(ff)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc=size=321x241:rate=10:duration=1",
                   "-f", "lavfi", "-i", "sine=frequency=440:duration=1", "-shortest", "-c:v", "libx264", "-c:a", "aac"])
            .arg(&clip)
            .status()
            .unwrap()
            .success();
        assert!(ok, "couldn't create the test clip");
        for target in ["mp4", "gif", "mp3", "wav", "webm"] {
            let out = convert(clip.to_str().unwrap(), target, Quality::Good).unwrap_or_else(|e| panic!("{target}: {e}"));
            assert!(out.size > 0, "{target} is empty");
        }
        let mp3 = dir.join("clip.mp3");
        for target in ["flac", "ogg", "m4a"] {
            convert(mp3.to_str().unwrap(), target, Quality::Good).unwrap_or_else(|e| panic!("{target}: {e}"));
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    /// A one-page PDF saying "Hello Easy2File" (xref is repaired by readers).
    const TINY_PDF: &str = "%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 144]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>endobj\n4 0 obj<</Length 52>>stream\nBT /F1 18 Tf 20 60 Td (Hello Easy2File) Tj ET\nendstream endobj\n5 0 obj<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>endobj\ntrailer<</Root 1 0 R>>\n%%EOF\n";

    #[test]
    fn pdf_text_and_pages() {
        let dir = std::env::temp_dir().join(format!("e2f-pdf-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let pdf = dir.join("hello.pdf");
        fs::write(&pdf, TINY_PDF).unwrap();

        let txt = convert(pdf.to_str().unwrap(), "txt", Quality::Good).unwrap();
        assert!(fs::read_to_string(&txt.path).unwrap().contains("Hello Easy2File"));

        let pages = convert(pdf.to_str().unwrap(), "png", Quality::Good).unwrap();
        assert!(pages.path.ends_with("hello pages"));
        let files: Vec<_> = fs::read_dir(&pages.path).unwrap().flatten().collect();
        assert_eq!(files.len(), 1, "one PNG per page");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn quality_changes_output_size() {
        tools();
        let Some(ff) = crate::engines::find("ffmpeg") else { return };
        let dir = std::env::temp_dir().join(format!("e2f-q-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let png = dir.join("noise.png");
        assert!(Command::new(ff)
            .args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "cellauto=s=640x480", "-frames:v", "1"])
            .arg(&png)
            .status()
            .unwrap()
            .success());
        let size = |q| {
            let out = convert(png.to_str().unwrap(), "jpg", q).unwrap();
            fs::remove_file(&out.path).unwrap();
            out.size
        };
        let (low, good, ultra) = (size(Quality::Low), size(Quality::Good), size(Quality::Ultra));
        assert!(low < good && good < ultra, "{low} < {good} < {ultra}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn image_to_webp_via_png() {
        tools();
        if crate::engines::find("cwebp").is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("e2f-webp-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        // A tiny GIF (not readable by cwebp directly) exercises the sips → PNG step.
        let gif = dir.join("dot.gif");
        fs::write(&gif, b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00!\xf9\x04\x00\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;").unwrap();
        let out = convert(gif.to_str().unwrap(), "webp", Quality::Good).unwrap();
        assert!(out.path.ends_with("dot.webp") && out.size > 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
