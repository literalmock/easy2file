import { usePacks } from "../lib/packs";
import { formatBytes } from "../lib/format";

const PHASE: Record<string, string> = {
  verifying: "Checking the download…",
  installing: "Installing…",
};

/** Shown in a target card when the chosen format needs a pack that isn't installed. */
export function PackPrompt({ packId }: { packId: string }) {
  const { packs, progress, errors, install, cancel } = usePacks();
  const pack = packs.find((p) => p.id === packId);
  if (!pack) return null;
  const prog = progress[packId];
  const error = errors[packId];

  if (prog) {
    const pct = prog.total ? Math.min(100, (prog.done / prog.total) * 100) : 0;
    return (
      <div className="pack-prompt busy" role="status">
        <div className="pack-prompt-row">
          <span className="pack-prompt-title">
            {prog.phase === "downloading"
              ? `Downloading ${formatBytes(prog.done)} of ${formatBytes(prog.total)}`
              : PHASE[prog.phase]}
          </span>
          {prog.phase === "downloading" && (
            <button className="text-button" onClick={() => cancel(packId)}>
              Cancel
            </button>
          )}
        </div>
        <div className={`pack-bar${prog.phase === "downloading" ? "" : " indeterminate"}`}>
          <div style={{ width: `${prog.phase === "downloading" ? pct : 100}%` }} />
        </div>
      </div>
    );
  }

  return (
    <div className="pack-prompt">
      <div className="pack-prompt-row">
        <span className="pack-prompt-text">
          <span className="pack-prompt-title">Needs the {pack.name}</span>
          <span className="pack-prompt-sub">
            {formatBytes(pack.downloadBytes)} one-time download · converting stays offline
          </span>
        </span>
        <button className="primary small" onClick={() => install(packId)}>
          {error ? "Retry" : "Download"}
        </button>
      </div>
      {error && <span className="pack-error">{error}</span>}
    </div>
  );
}
