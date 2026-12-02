import { useEffect, useRef } from "react";
import { ask } from "@tauri-apps/plugin-dialog";
import { usePacks } from "../lib/packs";
import { formatBytes } from "../lib/format";

const BUILT_IN = [
  { name: "Images", detail: "JPG, PNG, HEIC, TIFF, GIF, BMP, PDF" },
  { name: "Documents", detail: "DOCX, DOC, ODT, RTF, TXT, HTML" },
  { name: "Audio", detail: "WAV, AIFF, M4A" },
  { name: "PDF tools", detail: "PDF to text and to images" },
];

/** Sheet listing what's built in and the optional packs, with install / remove. */
export function PacksPanel({ onClose }: { onClose: () => void }) {
  const { packs, progress, errors, install, cancel, remove } = usePacks();
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    ref.current?.focus();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const confirmRemove = async (id: string, name: string) => {
    const ok = await ask(`Remove the ${name}? You can download it again any time.`, {
      title: "Remove pack",
      kind: "warning",
      okLabel: "Remove",
    });
    if (ok) remove(id);
  };

  return (
    <div className="sheet-backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div className="sheet" role="dialog" aria-modal="true" aria-label="Conversion packs" tabIndex={-1} ref={ref}>
        <header className="sheet-header">
          <h2>Conversion packs</h2>
          <button className="icon-button static" onClick={onClose} aria-label="Close">
            <svg viewBox="0 0 20 20"><path d="M5 5l10 10M15 5L5 15" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" /></svg>
          </button>
        </header>

        <section>
          <h3>Built into your Mac</h3>
          <ul className="builtin">
            {BUILT_IN.map((b) => (
              <li key={b.name}>
                <span className="check" aria-hidden>✓</span>
                <span className="builtin-name">{b.name}</span>
                <span className="builtin-detail">{b.detail}</span>
              </li>
            ))}
          </ul>
        </section>

        <section>
          <h3>Optional packs</h3>
          {packs.map((p) => {
            const prog = progress[p.id];
            const pct = prog?.total ? Math.min(100, (prog.done / prog.total) * 100) : 0;
            return (
              <div className="pack-item" key={p.id}>
                <div className="pack-info">
                  <span className="pack-name">
                    {p.name}
                    {p.installed && <span className="pill ok">{p.external ? "Using your LibreOffice" : "Installed"}</span>}
                  </span>
                  <span className="pack-desc">{p.description}</span>
                  <span className="pack-unlocks">Unlocks {p.unlocks}</span>
                  {prog && (
                    <div className="pack-progress">
                      <div className={`pack-bar${prog.phase === "downloading" ? "" : " indeterminate"}`}>
                        <div style={{ width: `${prog.phase === "downloading" ? pct : 100}%` }} />
                      </div>
                      <span>
                        {prog.phase === "downloading"
                          ? `${formatBytes(prog.done)} of ${formatBytes(prog.total)}`
                          : prog.phase === "verifying"
                            ? "Checking the download…"
                            : "Installing…"}
                      </span>
                    </div>
                  )}
                  {errors[p.id] && <span className="pack-error">{errors[p.id]}</span>}
                </div>
                <div className="pack-action">
                  {prog ? (
                    prog.phase === "downloading" && (
                      <button className="secondary" onClick={() => cancel(p.id)}>Cancel</button>
                    )
                  ) : p.installed && !p.external ? (
                    <>
                      <span className="pack-size">{formatBytes(p.diskBytes)}</span>
                      <button className="secondary" onClick={() => confirmRemove(p.id, p.name)}>Remove</button>
                    </>
                  ) : p.installed ? null : (
                    <>
                      <span className="pack-size">{formatBytes(p.downloadBytes)}</span>
                      <button className="primary" onClick={() => install(p.id)}>
                        {errors[p.id] ? "Retry" : "Download"}
                      </button>
                    </>
                  )}
                </div>
              </div>
            );
          })}
        </section>

        <footer className="sheet-footer">
          Packs download once from their official publishers and are checked before use. After that,
          every conversion runs on your Mac with networking blocked, and your files are never uploaded.
        </footer>
      </div>
    </div>
  );
}
