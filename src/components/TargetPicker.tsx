import { useEffect, useMemo, useRef, useState } from "react";
import type { TargetInfo } from "../lib/api";

type Props = {
  targets: TargetInfo[];
  selected: string | null;
  onPick: (ext: string) => void;
  onClose: () => void;
};

/** Popover grid of format chips, grouped by intent, with type-to-filter. */
export function TargetPicker({ targets, selected, onPick, onClose }: Props) {
  const [query, setQuery] = useState("");
  const ref = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    inputRef.current?.focus();
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    // Defer so the click that opened the picker doesn't close it.
    const id = setTimeout(() => document.addEventListener("mousedown", onDown));
    return () => {
      clearTimeout(id);
      document.removeEventListener("mousedown", onDown);
    };
  }, [onClose]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return targets;
    return targets.filter(
      (t) => t.ext.includes(q) || t.label.toLowerCase().includes(q),
    );
  }, [targets, query]);

  const groups = useMemo(() => {
    const map = new Map<string, TargetInfo[]>();
    for (const t of filtered) map.set(t.group, [...(map.get(t.group) ?? []), t]);
    return [...map.entries()];
  }, [filtered]);

  const firstAvailable = filtered.find((t) => t.available);

  return (
    <div
      className="picker"
      ref={ref}
      role="dialog"
      aria-label="Choose output format"
      onKeyDown={(e) => {
        if (e.key === "Escape") onClose();
        if (e.key === "Enter" && firstAvailable) onPick(firstAvailable.ext);
      }}
    >
      <input
        ref={inputRef}
        className="picker-search"
        placeholder="Search formats"
        value={query}
        onChange={(e) => setQuery(e.target.value)}
        spellCheck={false}
      />
      {groups.length === 0 && <p className="picker-empty">No matching formats</p>}
      {groups.map(([group, items]) => (
        <section key={group}>
          <h4>{group}</h4>
          <div className="chips">
            {items.map((t) => (
              <button
                key={t.ext}
                className={`chip${t.ext === selected ? " selected" : ""}${t.available ? "" : " locked"}`}
                onClick={() => onPick(t.ext)}
                title={t.requires ? `Needs the ${t.requires}` : t.label}
              >
                <span className="chip-ext">{t.ext.toUpperCase()}</span>
                <span className="chip-label">{t.requires ?? t.label}</span>
              </button>
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
