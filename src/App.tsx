import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { getCurrentWindow, UserAttentionType } from "@tauri-apps/api/window";
import { open, save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { convertFile, inspectFiles, moveOutputs, thumbnail, type FileInfo, type Quality } from "./lib/api";
import { countLabel, formatBytes } from "./lib/format";
import { isMuted, playSuccess, setMuted, unlockAudio } from "./lib/sound";
import { Row, type RowState } from "./components/Row";
import { PacksPanel } from "./components/PacksPanel";
import { SettingsMenu } from "./components/SettingsMenu";
import { applyLook, savedLook, type Look } from "./lib/appearance";
import {
  PacksContext,
  cancelPackInstall,
  installPack,
  listPacks,
  onPackProgress,
  removePack,
  type PackProgress,
  type PackStatus,
  type PacksState,
} from "./lib/packs";
import "./App.css";

type Phase = "empty" | "ready" | "converting" | "done";

const LAST_TARGET_KEY = (ext: string) => `easy2file.lastTarget.${ext}`;
const QUALITY_KEY = "easy2file.quality";
const savedQuality = (): Quality => {
  const q = localStorage.getItem(QUALITY_KEY);
  return q === "low" || q === "ultra" ? q : "good";
};

function newRow(files: FileInfo[]): RowState {
  const first = files[0];
  const remembered = localStorage.getItem(LAST_TARGET_KEY(first.ext));
  const target = first.targets.some((t) => t.ext === remembered && t.available) ? remembered : null;
  return {
    key: first.ext,
    ext: first.ext,
    kindLabel: first.kindLabel,
    files,
    targets: first.targets,
    target,
    quality: savedQuality(),
    thumb: null,
    status: "idle",
    done: 0,
    outputs: [],
    errors: [],
    outThumb: null,
  };
}

export default function App() {
  const [rows, setRows] = useState<RowState[]>([]);
  const [phase, setPhase] = useState<Phase>("empty");
  const [dragging, setDragging] = useState(false);
  const [muted, setMutedState] = useState(isMuted);
  const [packs, setPacks] = useState<PackStatus[]>([]);
  const [packProgress, setPackProgress] = useState<Record<string, PackProgress | undefined>>({});
  const [packErrors, setPackErrors] = useState<Record<string, string | undefined>>({});
  const [showPacks, setShowPacks] = useState(false);
  const [showSettings, setShowSettings] = useState(false);
  const [look, setLook] = useState<Look>(savedLook);
  useEffect(() => {
    applyLook(look);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- apply the saved look once
  }, []);
  const phaseRef = useRef(phase);
  // Thumbnails already asked for in the current list. Cleared whenever the list starts
  // over, so re-adding the same file shows its thumbnail again.
  const requested = useRef(new Set<string>());
  phaseRef.current = phase;
  const rowsRef = useRef(rows);
  rowsRef.current = rows;

  const updateRow = (key: string, patch: Partial<RowState> | ((r: RowState) => Partial<RowState>)) =>
    setRows((rs) => rs.map((r) => (r.key === key ? { ...r, ...(typeof patch === "function" ? patch(r) : patch) } : r)));

  // ───── Packs: list, live progress, and refreshing formats after a change ─────
  const refreshPacks = useCallback(() => listPacks().then(setPacks), []);
  useEffect(() => {
    refreshPacks();
    const un = onPackProgress((p) => setPackProgress((m) => ({ ...m, [p.id]: p })));
    return () => {
      un.then((f) => f());
    };
  }, [refreshPacks]);

  /** Re-check which formats are available for the files on screen. */
  const refreshTargets = useCallback(async () => {
    const current = rowsRef.current;
    const infos = await inspectFiles(current.map((r) => r.files[0].path));
    setRows((rs) =>
      rs.map((r) => {
        const info = infos.find((i) => i.ext === r.ext);
        return info ? { ...r, targets: info.targets } : r;
      }),
    );
  }, []);

  const packsState: PacksState = useMemo(
    () => ({
      packs,
      progress: packProgress,
      errors: packErrors,
      install: async (id) => {
        setPackErrors((m) => ({ ...m, [id]: undefined }));
        setPackProgress((m) => ({ ...m, [id]: { id, phase: "downloading", done: 0, total: 0 } }));
        try {
          await installPack(id);
        } catch (err) {
          const msg = String(err);
          if (msg !== "Cancelled") setPackErrors((m) => ({ ...m, [id]: msg }));
        }
        setPackProgress((m) => ({ ...m, [id]: undefined }));
        await refreshPacks();
        await refreshTargets();
      },
      cancel: (id) => cancelPackInstall(id),
      remove: async (id) => {
        try {
          await removePack(id);
        } catch (err) {
          setPackErrors((m) => ({ ...m, [id]: String(err) }));
        }
        await refreshPacks();
        await refreshTargets();
      },
    }),
    [packs, packProgress, packErrors, refreshPacks, refreshTargets],
  );

  const addPaths = useCallback(async (paths: string[]) => {
    if (phaseRef.current === "converting" || paths.length === 0) return;
    const infos = await inspectFiles(paths);
    if (infos.length === 0) return;

    // Starting fresh after a finished batch.
    const base = phaseRef.current === "done" ? [] : null;
    if (base) requested.current.clear();
    setPhase("ready");

    setRows((current) => {
      const rs = (base ?? current).map((r) => ({ ...r, files: [...r.files] }));
      for (const info of infos) {
        const row = rs.find((r) => r.key === info.ext);
        if (row) {
          if (!row.files.some((f) => f.path === info.path)) row.files.push(info);
        } else {
          rs.push(newRow([info]));
        }
      }
      return rs;
    });
  }, []);

  // Load Quick Look thumbnails for sources and finished results, once each.
  useEffect(() => {
    for (const r of rows) {
      const jobs: [string, keyof RowState][] = [];
      if (!r.thumb) jobs.push([r.files[0].path, "thumb"]);
      if (r.status === "done" && r.outputs[0] && !r.outThumb) jobs.push([r.outputs[0].path, "outThumb"]);
      for (const [path, field] of jobs) {
        const id = `${field}:${path}`;
        if (requested.current.has(id)) continue;
        requested.current.add(id);
        thumbnail(path).then((src) => src && updateRow(r.key, { [field]: src }));
      }
    }
  }, [rows]);

  // Native file drag and drop.
  useEffect(() => {
    const unlisten = getCurrentWebview().onDragDropEvent((e) => {
      const p = e.payload;
      if (p.type === "enter" || p.type === "over") setDragging(true);
      else if (p.type === "leave") setDragging(false);
      else if (p.type === "drop") {
        setDragging(false);
        addPaths(p.paths);
      }
    });
    return () => {
      unlisten.then((f) => f());
    };
  }, [addPaths]);

  const chooseFiles = async () => {
    const picked = await open({ multiple: true, directory: false });
    if (picked) addPaths(Array.isArray(picked) ? picked : [picked]);
  };

  const reset = () => {
    requested.current.clear();
    setRows([]);
    setPhase("empty");
  };

  const ready = rows.filter((r) => r.targets.find((t) => t.ext === r.target)?.available);
  const readyCount = ready.reduce((n, r) => n + r.files.length, 0);
  const totalFiles = rows.reduce((n, r) => n + r.files.length, 0);
  const totalSize = rows.reduce((n, r) => n + r.files.reduce((s, f) => s + f.size, 0), 0);

  const convertAll = async () => {
    unlockAudio(); // must happen during the click, before any await
    setPhase("converting");
    const jobs = [...ready];
    for (const row of jobs) {
      updateRow(row.key, { status: "converting", done: 0, outputs: [], errors: [] });
      localStorage.setItem(LAST_TARGET_KEY(row.ext), row.target!);
      for (const file of row.files) {
        try {
          const out = await convertFile(file.path, row.target!, row.quality);
          updateRow(row.key, (r) => ({ outputs: [...r.outputs, out], done: r.done + 1 }));
        } catch (err) {
          updateRow(row.key, (r) => ({ errors: [...r.errors, String(err)], done: r.done + 1 }));
        }
      }
      updateRow(row.key, { status: "done" });
    }

    setPhase("done");
    playSuccess();
    const win = getCurrentWindow();
    if (!(await win.isFocused())) win.requestUserAttention(UserAttentionType.Informational);
  };

  const outputs = rows.flatMap((r) => r.outputs);

  const saveAs = async () => {
    let dest: string | null;
    if (outputs.length === 1) {
      dest = await save({ defaultPath: outputs[0].path });
    } else {
      const picked = await open({ directory: true, title: "Choose a folder for the converted files" });
      dest = Array.isArray(picked) ? picked[0] : picked;
    }
    if (!dest) return;
    try {
      const moved = await moveOutputs(outputs.map((o) => o.path), dest);
      let i = 0;
      setRows((rs) => rs.map((r) => ({ ...r, outputs: r.outputs.map((o) => ({ ...o, path: moved[i++] })) })));
      revealItemInDir(moved[0]);
    } catch (err) {
      alert(String(err));
    }
  };

  const failed = rows.reduce((n, r) => n + r.errors.length, 0);
  const hero = rows.length === 1;
  const locked = phase === "converting" || phase === "done";

  return (
    <PacksContext.Provider value={packsState}>
    <div className={`app phase-${phase}${dragging ? " dragging" : ""}`}>
      <header className="titlebar" data-tauri-drag-region>
        <span className="title" data-tauri-drag-region>
          Easy2File Converter
        </span>
        <button
          className="icon-button packs-button"
          onClick={() => setShowPacks(true)}
          aria-label="Conversion packs"
          title="Conversion packs"
        >
          <svg viewBox="0 0 20 20" aria-hidden>
            <path d="M10 2.5l6.5 3.6v7.8L10 17.5l-6.5-3.6V6.1z" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinejoin="round" />
            <path d="M3.5 6.1L10 9.7l6.5-3.6M10 9.7v7.8" fill="none" stroke="currentColor" strokeWidth="1.4" strokeLinejoin="round" />
          </svg>
          {Object.values(packProgress).some(Boolean) && <span className="busy-dot" aria-hidden />}
        </button>
        <button
          className={`icon-button${showSettings ? " active" : ""}`}
          data-settings-toggle
          onClick={() => setShowSettings((v) => !v)}
          aria-label="Settings"
          aria-expanded={showSettings}
          title="Settings"
        >
          <svg viewBox="0 0 20 20" aria-hidden>
            <path d="M4 6h7M15 6h1M4 14h1M9 14h7" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
            <circle cx="13" cy="6" r="2" fill="none" stroke="currentColor" strokeWidth="1.5" />
            <circle cx="7" cy="14" r="2" fill="none" stroke="currentColor" strokeWidth="1.5" />
          </svg>
        </button>
        {showSettings && (
          <SettingsMenu
            look={look}
            onLook={(l) => {
              setLook(l);
              applyLook(l);
            }}
            muted={muted}
            onMuted={(m) => {
              setMuted(m);
              setMutedState(m);
            }}
            onClose={() => setShowSettings(false)}
          />
        )}
      </header>

      {phase === "empty" ? (
        <main className="empty">
          <button className={`dropzone${dragging ? " over" : ""}`} onClick={chooseFiles}>
            <svg className="drop-icon" viewBox="0 0 48 48" aria-hidden>
              <path d="M14 6h14l10 10v24a2 2 0 01-2 2H14a2 2 0 01-2-2V8a2 2 0 012-2z" fill="none" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" />
              <path d="M28 6v10h10" fill="none" stroke="currentColor" strokeWidth="2" strokeLinejoin="round" />
              <path d="M25 22v12m-5-5l5 5 5-5" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
            <span className="drop-title">{dragging ? "Release to add" : "Drop files to convert"}</span>
            <span className="drop-sub">
              or <span className="link">choose files</span>
            </span>
            <span className="drop-hint">Images · video · audio · PDF · documents</span>
            <span className="offline-note">
              <svg viewBox="0 0 16 16" aria-hidden>
                <path d="M4.5 7V5a3.5 3.5 0 017 0v2" fill="none" stroke="currentColor" strokeWidth="1.4" />
                <rect x="3" y="7" width="10" height="7" rx="1.8" fill="currentColor" />
              </svg>
              Works offline. Your files never leave your Mac.
            </span>
          </button>
        </main>
      ) : (
        <>
          <div className="summary">
            <span>
              {countLabel(totalFiles, "File")} · {formatBytes(totalSize)}
            </span>
            {!locked && (
              <span className="summary-actions">
                <button className="text-button" onClick={chooseFiles}>Add files</button>
                <button className="text-button" onClick={reset}>Clear</button>
              </span>
            )}
          </div>
          <main className={`rows${hero ? " single" : ""}`}>
            {rows.map((r) => (
              <Row
                key={r.key}
                row={r}
                hero={hero}
                locked={locked}
                onPick={(ext) => updateRow(r.key, { target: ext })}
                onQuality={(quality) => {
                  localStorage.setItem(QUALITY_KEY, quality);
                  updateRow(r.key, { quality });
                }}
                onRemove={() => {
                  const rest = rows.filter((x) => x.key !== r.key);
                  setRows(rest);
                  if (rest.length === 0) {
                    requested.current.clear();
                    setPhase("empty");
                  }
                }}
              />
            ))}
            {!locked && (
              <button className={`add-more${hero ? " hero" : ""}`} onClick={chooseFiles}>
                <span className="plus" aria-hidden>+</span>
                <span>
                  Add more files
                  <small>or drop them anywhere · convert many at once</small>
                </span>
              </button>
            )}
          </main>
          <footer className="actions">
            {phase === "done" ? (
              <>
                <span className="status-text" role="status">
                  {outputs.length > 0 ? `Saved next to the original${outputs.length > 1 ? "s" : ""}` : "Nothing was converted"}
                  {failed > 0 && ` · ${failed} failed`}
                </span>
                <button className="secondary" onClick={reset}>Convert more</button>
                {outputs.length > 0 && <button className="secondary" onClick={saveAs}>Save As…</button>}
                {outputs.length > 0 && (
                  <button className="primary" onClick={() => revealItemInDir(outputs[0].path)} autoFocus>
                    Show in Finder
                  </button>
                )}
              </>
            ) : (
              <>
                <span className="status-text">
                  {phase === "converting"
                    ? "Converting…"
                    : readyCount === 0
                      ? "Choose a format to continue"
                      : readyCount < totalFiles
                        ? `${totalFiles - readyCount} file${totalFiles - readyCount > 1 ? "s" : ""} will be skipped`
                        : ""}
                </span>
                <button className="primary" disabled={readyCount === 0 || phase === "converting"} onClick={convertAll}>
                  {phase === "converting" ? "Converting…" : readyCount > 1 ? `Convert ${readyCount} files` : "Convert"}
                </button>
              </>
            )}
          </footer>
          {dragging && phase !== "converting" && <div className="drop-overlay">Drop to add files</div>}
        </>
      )}
      {showPacks && <PacksPanel onClose={() => setShowPacks(false)} />}
    </div>
    </PacksContext.Provider>
  );
}
