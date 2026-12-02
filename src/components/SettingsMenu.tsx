import { useEffect, useRef } from "react";
import { LOOKS, type Look } from "../lib/appearance";
import { playSuccess, unlockAudio } from "../lib/sound";

type Props = {
  look: Look;
  onLook: (l: Look) => void;
  muted: boolean;
  onMuted: (m: boolean) => void;
  onClose: () => void;
};

/** Title-bar popover: window appearance and the completion sound. */
export function SettingsMenu({ look, onLook, muted, onMuted, onClose }: Props) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const onDown = (e: MouseEvent) => {
      const t = e.target as Element;
      // The Settings button toggles the menu itself, so ignore clicks on it here.
      if (t.closest?.("[data-settings-toggle]")) return;
      if (ref.current && !ref.current.contains(t)) onClose();
    };
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    const id = setTimeout(() => document.addEventListener("mousedown", onDown));
    window.addEventListener("keydown", onKey);
    return () => {
      clearTimeout(id);
      document.removeEventListener("mousedown", onDown);
      window.removeEventListener("keydown", onKey);
    };
  }, [onClose]);

  const current = LOOKS.find((l) => l.id === look)!;

  return (
    <div className="settings-menu" ref={ref} role="dialog" aria-label="Settings">
      <h4>Appearance</h4>
      <div className="looks" role="radiogroup" aria-label="Appearance">
        {LOOKS.map((l) => (
          <button
            key={l.id}
            role="radio"
            aria-checked={l.id === look}
            className={`look-tile${l.id === look ? " on" : ""}`}
            onClick={() => onLook(l.id)}
            title={l.hint}
          >
            <span className={`swatch swatch-${l.id}`} aria-hidden>
              <span className="swatch-card" />
              <span className="swatch-card" />
            </span>
            <span className="look-name">{l.name}</span>
          </button>
        ))}
      </div>
      <p className="look-hint">{current.hint}</p>

      <div className="settings-row">
        <span>
          Completion sound
          <small>Plays once when a batch finishes</small>
        </span>
        <button
          className={`switch${muted ? "" : " on"}`}
          role="switch"
          aria-checked={!muted}
          aria-label="Completion sound"
          onClick={() => {
            onMuted(!muted);
            if (muted) {
              // Turning it on: play it once so people hear what it sounds like.
              unlockAudio();
              playSuccess();
            }
          }}
        >
          <span />
        </button>
      </div>
    </div>
  );
}
