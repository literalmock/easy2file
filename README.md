<p align="center">
  <img src="assets/icon.png" width="128" alt="Easy2File Converter icon">
</p>

<h1 align="center">Easy2File Converter</h1>

<p align="center">
  Drop a file, pick a format, done. A private, offline file converter for macOS.<br>
  <a href="../../releases/latest"><b>Download for Mac</b></a> · Apple Silicon · macOS 13+
</p>

---

## Features

- **Drop-first UI.** Drop files anywhere and the format picker only offers formats that file can become.
- **Batches.** Drop many files at once. Each file type gets its own row and target format.
- **Quality presets.** Low / Good / Ultra High for every lossy format (JPEG, HEIC, WebP, MP4, WebM, GIF, MP3…).
- **Native feel.** macOS blur (Frosted, Clear glass, Aurora, Solid), Quick Look thumbnails, live size readout, and a completion chime.
- **Finder-style output.** Results save next to the original (`photo 2.jpg` if taken), with Show in Finder and Save As.

## Privacy: your files never leave your Mac

- Every converter runs inside a **macOS sandbox with networking denied** (`sandbox-exec`), so a tool or document can't reach the internet. A test checks this on every build.
- The UI has a strict Content Security Policy, a bundled font, and **no analytics, telemetry or updater**.
- The only time the app goes online is when you click **Download** on an optional pack. It fetches a pinned file from the tool's official publisher and checks its **SHA-256** before installing.

## What it converts

| Category | Formats | Engine |
|---|---|---|
| Images | JPG, PNG, HEIC, TIFF, GIF, BMP, PDF | macOS `sips` (built in) |
| Documents | DOCX, DOC, ODT, RTF, TXT, HTML | macOS `textutil` (built in) |
| Audio | WAV, AIFF, M4A | macOS `afconvert` (built in) |
| PDF | to text, to JPG/PNG (one per page) | macOS PDFKit (built in) |
| Video & more audio | MP4, MOV, WebM, GIF, MP3, FLAC, OGG, WebP | **Media pack**: FFmpeg 9.1 (29 MB) |
| Office | DOCX, XLSX, PPTX, Pages, Numbers, Keynote ↔ PDF | **Office pack**: LibreOffice 26.8 (300 MB), or your own LibreOffice.app |

## Tech stack

| Layer | Tools |
|---|---|
| App shell | [Tauri 2](https://tauri.app) (Rust backend, system WebKit view, ~2 MB download) |
| Backend | Rust: format registry, converters, pack installer (`sha2`, `serde`) |
| Frontend | React 19, TypeScript, Vite |
| Design | Geist Variable font (bundled), OKLCH color palette, CSS spring animations, native vibrancy |
| Sound | Web Audio: the chime is synthesized live, with no audio files |
| Converters | `sips`, `textutil`, `afconvert`, PDFKit (via `osascript`), Quick Look (`qlmanage`), FFmpeg, LibreOffice |
| Packaging | Tauri bundler, [dmgbuild](https://github.com/dmgbuild/dmgbuild) for the installer window |

## How it works

```
React UI ──invoke──▶ Rust commands ──▶ formats.rs   which formats each file can become
   ▲                       │           convert.rs   runs the right engine
   │ events                │           engines.rs   finds tools, wraps them in the
   │ (pack progress)       │                        no-network sandbox
   └───────────────────────┘           packs.rs     download → SHA-256 → unpack → test run
```

1. **Inspect.** Dropped files are grouped by type. Rust returns the valid target formats and whether each needs a pack.
2. **Convert.** Each file runs through its engine as `sandbox-exec -p '(deny network*)' <tool> …` on a worker thread.
3. **Packs.** Downloads use system `curl` in 6 parallel chunks, are verified against a pinned SHA-256, unpacked, and test-run before they're switched in. No networking code is compiled into the app.

## Install

1. Download the `.dmg` from [Releases](../../releases/latest) and drag the app into **Applications**.
2. The app isn't notarized yet, so on first launch macOS will block it. Open **System Settings → Privacy & Security**, scroll down, and click **Open Anyway**. You only need to do this once.

## Build from source

Requirements: macOS on Apple Silicon, [Rust](https://rustup.rs), Node.js 22+, Xcode Command Line Tools.

```bash
npm install
npm run tauri dev        # run in development
npm run release          # build the DMG → src-tauri/target/release/
cd src-tauri && cargo test   # Rust tests (conversions, sandbox, checksums)
```

## Project structure

```
src/                React UI (App.tsx, components/, lib/)
src-tauri/src/      Rust: lib.rs (commands), formats.rs, convert.rs, engines.rs, packs.rs
src-tauri/resources/pdf.js   PDFKit helper (text + page rendering)
scripts/            release.sh, dmg-settings.py
```

## Credits

[FFmpeg](https://ffmpeg.org) (LGPL/GPL; macOS builds by [Martin Riedl](https://ffmpeg.martin-riedl.de)) · [LibreOffice](https://www.libreoffice.org) (MPL 2.0) · [Geist](https://vercel.com/font) (SIL OFL). Packs are downloaded from their publishers and aren't redistributed in this repository.

© 2026 Easy2File Converter. All rights reserved.
