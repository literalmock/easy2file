//! Which formats we read, and which formats each one can be converted into.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engine {
    /// macOS built-in image converter.
    Sips,
    /// macOS built-in text/document converter.
    Textutil,
    /// macOS built-in audio converter.
    Afconvert,
    /// macOS PDFKit (built in), via a small script run by osascript.
    PdfKit,
    /// Downloadable packs.
    Ffmpeg,
    /// WebP via FFmpeg's libwebp, or cwebp where available (tests).
    Webp,
    LibreOffice,
}

impl Engine {
    /// Name of the downloadable pack this engine needs, or None if built into macOS.
    pub fn pack(self) -> Option<&'static str> {
        match self {
            Engine::Sips | Engine::Textutil | Engine::Afconvert | Engine::PdfKit => None,
            Engine::Ffmpeg | Engine::Webp => Some("Media pack"),
            Engine::LibreOffice => Some("Office pack"),
        }
    }

    /// Id of the pack that provides this engine ("media", "office").
    pub fn pack_id(self) -> Option<&'static str> {
        match self {
            Engine::Ffmpeg | Engine::Webp => Some("media"),
            Engine::LibreOffice => Some("office"),
            _ => None,
        }
    }

    pub fn available(self) -> bool {
        use crate::engines::{ffmpeg_has_encoder, find};
        match self {
            Engine::Sips | Engine::Textutil | Engine::Afconvert | Engine::PdfKit => true,
            Engine::Ffmpeg => find("ffmpeg").is_some(),
            Engine::Webp => find("cwebp").is_some() || ffmpeg_has_encoder("libwebp"),
            Engine::LibreOffice => find("soffice").is_some(),
        }
    }
}

/// How hard to compress. Only offered for lossy outputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Quality {
    Low,
    Good,
    Ultra,
}

impl Quality {
    /// Pick one of three values: (low, good, ultra).
    pub fn pick<T>(self, low: T, good: T, ultra: T) -> T {
        match self {
            Quality::Low => low,
            Quality::Good => good,
            Quality::Ultra => ultra,
        }
    }
}

/// Whether the quality choice changes the result for this engine and output format.
pub fn has_quality(engine: Engine, target: &str) -> bool {
    match engine {
        Engine::Sips => matches!(target, "jpg" | "heic"),
        Engine::Webp => true,
        Engine::Afconvert => target == "m4a",
        Engine::Ffmpeg => matches!(target, "mp4" | "mov" | "webm" | "gif" | "mp3" | "m4a" | "ogg"),
        Engine::PdfKit => matches!(target, "jpg" | "png"),
        Engine::Textutil | Engine::LibreOffice => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Image,
    Video,
    Audio,
    Pdf,
    Document,
    Spreadsheet,
    Presentation,
    Unknown,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Image => "Image",
            Kind::Video => "Video",
            Kind::Audio => "Audio",
            Kind::Pdf => "PDF",
            Kind::Document => "Document",
            Kind::Spreadsheet => "Spreadsheet",
            Kind::Presentation => "Presentation",
            Kind::Unknown => "File",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetInfo {
    pub ext: &'static str,
    pub label: &'static str,
    pub group: &'static str,
    pub available: bool,
    pub requires: Option<&'static str>,
    /// Pack id to install when not available ("media", "office").
    pub pack: Option<&'static str>,
    /// True when Low / Good / Ultra High changes the output.
    pub quality: bool,
}

/// Lowercase and merge aliases, so "JPEG" and "jpg" are the same format.
pub fn normalize_ext(ext: &str) -> String {
    let e = ext.to_ascii_lowercase();
    match e.as_str() {
        "jpeg" | "jpe" => "jpg".into(),
        "tif" => "tiff".into(),
        "aif" => "aiff".into(),
        "htm" => "html".into(),
        "heif" => "heic".into(),
        _ => e,
    }
}

pub fn kind_of(ext: &str) -> Kind {
    match ext {
        "jpg" | "png" | "heic" | "tiff" | "gif" | "bmp" | "webp" | "psd" => Kind::Image,
        "mp4" | "mov" | "m4v" | "mkv" | "avi" | "webm" => Kind::Video,
        "mp3" | "wav" | "m4a" | "aac" | "flac" | "ogg" | "opus" | "aiff" | "caf" => Kind::Audio,
        "pdf" => Kind::Pdf,
        "docx" | "doc" | "odt" | "rtf" | "txt" | "html" | "pages" => Kind::Document,
        "xlsx" | "xls" | "ods" | "csv" | "numbers" => Kind::Spreadsheet,
        "pptx" | "ppt" | "odp" | "key" => Kind::Presentation,
        _ => Kind::Unknown,
    }
}

struct Spec {
    ext: &'static str,
    label: &'static str,
    group: &'static str,
    engine: Engine,
}

const fn t(ext: &'static str, label: &'static str, group: &'static str, engine: Engine) -> Spec {
    Spec { ext, label, group, engine }
}

/// Formats `afconvert` can read on current macOS.
const AFCONVERT_INPUTS: &[&str] = &["mp3", "wav", "m4a", "aac", "aiff", "caf", "flac"];
/// Formats `textutil` can read.
const TEXTUTIL_INPUTS: &[&str] = &["docx", "doc", "odt", "rtf", "txt", "html"];

fn specs_for(src: &str) -> Vec<Spec> {
    use Engine::*;
    match kind_of(src) {
        Kind::Image => vec![
            t("jpg", "JPEG image", "Popular", Sips),
            t("png", "PNG image", "Popular", Sips),
            t("pdf", "PDF document", "Popular", Sips),
            t("heic", "HEIC, half the size of JPEG", "Smaller", Sips),
            t("webp", "WebP for the web", "Smaller", Webp),
            t("tiff", "TIFF, lossless", "Editing & print", Sips),
            t("bmp", "Bitmap", "Editing & print", Sips),
            t("gif", "GIF", "Editing & print", Sips),
        ],
        Kind::Video => vec![
            t("mp4", "MP4, plays everywhere", "Video", Ffmpeg),
            t("mov", "QuickTime movie", "Video", Ffmpeg),
            t("webm", "WebM for the web", "Video", Ffmpeg),
            t("gif", "Animated GIF", "Animation", Ffmpeg),
            t("mp3", "MP3 audio only", "Audio only", Ffmpeg),
            t("m4a", "M4A audio only", "Audio only", Ffmpeg),
            t("wav", "WAV audio only", "Audio only", Ffmpeg),
        ],
        Kind::Audio => {
            let builtin = AFCONVERT_INPUTS.contains(&src);
            let pick = |e| if builtin { e } else { Ffmpeg };
            vec![
                t("mp3", "MP3, plays everywhere", "Popular", Ffmpeg),
                t("m4a", "M4A (AAC), Apple-friendly", "Popular", pick(Afconvert)),
                t("wav", "WAV, uncompressed", "Lossless", pick(Afconvert)),
                t("aiff", "AIFF, uncompressed", "Lossless", pick(Afconvert)),
                t("flac", "FLAC, compressed lossless", "Lossless", Ffmpeg),
                t("ogg", "Ogg (Opus)", "Other", Ffmpeg),
            ]
        }
        Kind::Pdf => vec![
            t("docx", "Word document", "Edit", LibreOffice),
            t("txt", "Plain text", "Edit", PdfKit),
            t("jpg", "JPEG, one per page", "Images", PdfKit),
            t("png", "PNG, one per page", "Images", PdfKit),
        ],
        Kind::Document => {
            let builtin = TEXTUTIL_INPUTS.contains(&src);
            let pick = |e| if builtin { e } else { LibreOffice };
            vec![
                t("pdf", "PDF document", "Popular", LibreOffice),
                t("docx", "Word document", "Popular", pick(Textutil)),
                t("txt", "Plain text", "Popular", pick(Textutil)),
                t("rtf", "Rich text", "Other", pick(Textutil)),
                t("odt", "OpenDocument text", "Other", pick(Textutil)),
                t("html", "Web page", "Other", pick(Textutil)),
                t("doc", "Word 97–2003", "Other", pick(Textutil)),
            ]
        }
        Kind::Spreadsheet => vec![
            t("pdf", "PDF document", "Popular", LibreOffice),
            t("xlsx", "Excel workbook", "Popular", LibreOffice),
            t("csv", "CSV, first sheet", "Data", LibreOffice),
            t("ods", "OpenDocument sheet", "Other", LibreOffice),
        ],
        Kind::Presentation => vec![
            t("pdf", "PDF document", "Popular", LibreOffice),
            t("pptx", "PowerPoint", "Popular", LibreOffice),
            t("odp", "OpenDocument slides", "Other", LibreOffice),
        ],
        Kind::Unknown => vec![],
    }
}

pub fn targets_for(src: &str) -> Vec<TargetInfo> {
    specs_for(src)
        .into_iter()
        .filter(|s| s.ext != src)
        .map(|s| {
            let available = s.engine.available();
            TargetInfo {
                ext: s.ext,
                label: s.label,
                group: s.group,
                available,
                requires: if available { None } else { s.engine.pack() },
                pack: if available { None } else { s.engine.pack_id() },
                quality: has_quality(s.engine, s.ext),
            }
        })
        .collect()
}

pub fn engine_for(src: &str, target: &str) -> Option<Engine> {
    specs_for(src)
        .into_iter()
        .find(|s| s.ext == target && s.ext != src)
        .map(|s| s.engine)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_are_merged() {
        assert_eq!(normalize_ext("JPEG"), "jpg");
        assert_eq!(normalize_ext("tif"), "tiff");
    }

    #[test]
    fn never_offers_same_format() {
        assert!(targets_for("png").iter().all(|t| t.ext != "png"));
        assert!(engine_for("png", "png").is_none());
    }

    #[test]
    fn builtin_engines_chosen_when_possible() {
        assert_eq!(engine_for("heic", "jpg"), Some(Engine::Sips));
        assert_eq!(engine_for("docx", "txt"), Some(Engine::Textutil));
        assert_eq!(engine_for("pages", "txt"), Some(Engine::LibreOffice));
        assert_eq!(engine_for("mp3", "wav"), Some(Engine::Afconvert));
        assert_eq!(engine_for("ogg", "wav"), Some(Engine::Ffmpeg));
    }

    #[test]
    fn quality_only_for_lossy_outputs() {
        let q = |src: &str, t: &str| targets_for(src).into_iter().find(|x| x.ext == t).unwrap().quality;
        assert!(q("png", "jpg") && q("mov", "mp4") && q("wav", "mp3"));
        assert!(!q("jpg", "png") && !q("mp3", "wav") && !q("docx", "txt"));
    }

    #[test]
    fn unknown_has_no_targets() {
        assert!(targets_for("xyz").is_empty());
    }
}
