import { useEffect, useId, useState } from "react";
import type { FileInfo, Output, Quality, TargetInfo } from "../lib/api";
import { countLabel, formatBytes, middleTruncate } from "../lib/format";
import { TargetPicker } from "./TargetPicker";
import { PackPrompt } from "./PackPrompt";

export type RowStatus = "idle" | "converting" | "done";

export type RowState = {
  key: string;
  ext: string;
  kindLabel: string;
  files: FileInfo[];
  targets: TargetInfo[];
  target: string | null;
  quality: Quality;
  thumb: string | null;
  status: RowStatus;
  done: number;
  outputs: Output[];
  errors: string[];
  outThumb: string | null;
};

type Props = {
  row: RowState;
  hero: boolean;
  locked: boolean;
  onPick: (ext: string) => void;
  onQuality: (q: Quality) => void;
  onRemove: () => void;
};

const QUALITIES: { id: Quality; label: string; hint: string }[] = [
  { id: "low", label: "Low", hint: "Smallest file, fine for sharing" },
  { id: "good", label: "Good", hint: "Balanced size and quality" },
  { id: "ultra", label: "Ultra High", hint: "Best quality, larger file" },
];

function QualityPicker({ value, onChange, disabled }: { value: Quality; onChange: (q: Quality) => void; disabled: boolean }) {
  const index = QUALITIES.findIndex((q) => q.id === value);
  const labelId = useId();
  return (
    <div className="quality">
      <span className="quality-label" id={labelId}>Quality</span>
      <div className="segmented" role="radiogroup" aria-labelledby={labelId} style={{ ["--i" as string]: index }}>
        <span className="segmented-thumb" aria-hidden />
        {QUALITIES.map((q) => (
          <button
            key={q.id}
            role="radio"
            aria-checked={q.id === value}
            className={q.id === value ? "on" : ""}
            onClick={() => onChange(q.id)}
            disabled={disabled}
            title={q.hint}
          >
            {q.label}
          </button>
        ))}
      </div>
      <span className="quality-hint">{QUALITIES[index].hint}</span>
    </div>
  );
}

/** Animate a number toward `to` over ~700 ms. */
function useCountTo(to: number, from: number) {
  const [value, setValue] = useState(from);
  useEffect(() => {
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      setValue(to);
      return;
    }
    let raf = 0;
    const start = performance.now();
    const tick = (now: number) => {
      const p = Math.min(1, (now - start) / 700);
      const eased = 1 - Math.pow(1 - p, 3);
      setValue(from + (to - from) * eased);
      if (p < 1) raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [to, from]);
  return value;
}

function Thumb({ src, ext, big }: { src: string | null; ext: string; big: boolean }) {
  return (
    <div className={`thumb${big ? " big" : ""}`}>
      {src ? <img src={src} alt="" draggable={false} /> : <span className="thumb-glyph">{ext.toUpperCase()}</span>}
    </div>
  );
}

export function Row({ row, hero, locked, onPick, onQuality, onRemove }: Props) {
  const [open, setOpen] = useState(false);
  const inSize = row.files.reduce((s, f) => s + f.size, 0);
  const outSize = row.outputs.reduce((s, o) => s + o.size, 0);
  const many = row.files.length > 1;
  const target = row.targets.find((t) => t.ext === row.target) ?? null;
  const unsupported = row.targets.length === 0;
  const pct = row.files.length ? row.done / row.files.length : 0;

  return (
    <div className={`row ${hero ? "hero" : "compact"} status-${row.status}`}>
      {/* Source */}
      <div className={`card source${many ? " stacked" : ""}`}>
        {!locked && (
          <button className="remove" onClick={onRemove} aria-label={`Remove ${row.ext} files`}>
            ×
          </button>
        )}
        <Thumb src={row.thumb} ext={row.ext} big={hero} />
        <div className="card-text">
          <span className="badge">{row.ext.toUpperCase()}</span>
          <span className="name" title={row.files.map((f) => f.name).join("\n")}>
            {many ? countLabel(row.files.length, row.kindLabel) : middleTruncate(row.files[0].name, hero ? 26 : 32)}
          </span>
          <span className="meta">
            {formatBytes(inSize)} · {row.kindLabel}
          </span>
        </div>
      </div>

      {/* Connector: arrow that becomes a progress line */}
      <div className="connector" aria-hidden={row.status !== "converting"}>
        <div className="track">
          <div className="fill" style={{ transform: `scaleX(${row.status === "done" ? 1 : pct})` }} />
        </div>
        <svg className="arrowhead" viewBox="0 0 10 16">
          <path d="M1 1l7 7-7 7" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
        {row.status === "converting" && many && (
          <span className="progress-count" role="status">
            {row.done} of {row.files.length}
          </span>
        )}
      </div>

      {/* Target */}
      <div className={`card target${row.status === "done" ? " finished" : ""}`}>
        {row.status === "done" && row.outputs.length > 0 ? (
          <DoneTarget row={row} hero={hero} inSize={inSize} outSize={outSize} />
        ) : unsupported ? (
          <div className="card-text unsupported">
            <span className="name">Not supported yet</span>
            <span className="meta">Easy2File can't convert .{row.ext} files yet</span>
          </div>
        ) : (
          <>
            {hero && <Thumb src={null} ext={row.target ?? "?"} big />}
            <div className="card-text">
              <button
                className={`format-button${target ? "" : " empty"}`}
                onClick={() => setOpen((o) => !o)}
                disabled={locked}
                aria-haspopup="dialog"
                aria-expanded={open}
              >
                {target ? target.ext.toUpperCase() : "Choose format"}
                <svg viewBox="0 0 10 6" aria-hidden>
                  <path d="M1 1l4 4 4-4" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
                </svg>
              </button>
              <span className="meta">
                {target ? target.label : `${row.targets.length} formats available`}
              </span>
              {target?.pack && !locked && <PackPrompt packId={target.pack} />}
              {target?.quality && target.available && (
                <QualityPicker value={row.quality} onChange={onQuality} disabled={locked} />
              )}
            </div>
            {open && (
              <TargetPicker
                targets={row.targets}
                selected={row.target}
                onPick={(ext) => {
                  onPick(ext);
                  setOpen(false);
                }}
                onClose={() => setOpen(false)}
              />
            )}
          </>
        )}
      </div>

      {row.errors.length > 0 && (
        <p className="row-error" role="alert">
          {row.errors.length === row.files.length ? "" : `${row.errors.length} of ${row.files.length} failed. `}
          {row.errors[0]}
        </p>
      )}
    </div>
  );
}

function DoneTarget({ row, hero, inSize, outSize }: { row: RowState; hero: boolean; inSize: number; outSize: number }) {
  const shown = useCountTo(outSize, inSize);
  const delta = inSize > 0 ? Math.round(((outSize - inSize) / inSize) * 100) : 0;
  const ok = row.outputs.length;
  const firstName = row.outputs[0].path.split("/").pop() ?? "";

  return (
    <>
      {hero && (
        <div className="reveal">
          <Thumb src={row.outThumb} ext={row.target ?? ""} big />
        </div>
      )}
      <div className="card-text">
        <span className="badge flip">{row.target?.toUpperCase()}</span>
        <span className="name">{ok > 1 ? countLabel(ok, row.kindLabel) : middleTruncate(firstName, hero ? 26 : 32)}</span>
        <span className="meta size-readout">
          {formatBytes(inSize)} → {formatBytes(Math.round(shown))}
          {delta !== 0 && <em className={delta < 0 ? "smaller" : "larger"}>{delta > 0 ? `+${delta}` : delta}%</em>}
        </span>
      </div>
    </>
  );
}
