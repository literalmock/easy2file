import { Effect, EffectState, getCurrentWindow } from "@tauri-apps/api/window";

export type Look = "frosted" | "glass" | "aurora" | "solid";

export const LOOKS: { id: Look; name: string; hint: string }[] = [
  { id: "frosted", name: "Frosted", hint: "Soft blur of your desktop, like Finder's sidebar" },
  { id: "glass", name: "Clear glass", hint: "Lighter blur that lets more color through" },
  { id: "aurora", name: "Aurora", hint: "Frosted, with a gentle glow in your accent color" },
  { id: "solid", name: "Solid", hint: "No transparency" },
];

const KEY = "easy2file.look";

export const savedLook = (): Look => {
  const v = localStorage.getItem(KEY);
  return LOOKS.some((l) => l.id === v) ? (v as Look) : "frosted";
};

/** Apply a look: the native macOS blur material plus a class for the matching CSS. */
export async function applyLook(look: Look) {
  localStorage.setItem(KEY, look);
  document.documentElement.dataset.look = look;
  const effect =
    look === "glass" ? Effect.UnderWindowBackground : look === "solid" ? null : Effect.Sidebar;
  const win = getCurrentWindow();
  if (effect) {
    await win.setEffects({ effects: [effect], state: EffectState.FollowsWindowActiveState });
  } else {
    await win.clearEffects();
  }
}
