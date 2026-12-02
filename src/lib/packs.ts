import { createContext, useContext } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export type PackStatus = {
  id: string;
  name: string;
  description: string;
  unlocks: string;
  version: string;
  downloadBytes: number;
  installed: boolean;
  /** Provided by an app the user installed (e.g. LibreOffice in /Applications). */
  external: boolean;
  diskBytes: number;
  installing: boolean;
};

export type PackProgress = {
  id: string;
  phase: "downloading" | "verifying" | "installing";
  done: number;
  total: number;
};

export const listPacks = () => invoke<PackStatus[]>("list_packs");
export const installPack = (id: string) => invoke<void>("install_pack", { id });
export const cancelPackInstall = (id: string) => invoke<void>("cancel_pack_install", { id });
export const removePack = (id: string) => invoke<void>("remove_pack", { id });
export const onPackProgress = (cb: (p: PackProgress) => void) =>
  listen<PackProgress>("pack-progress", (e) => cb(e.payload));

export type PacksState = {
  packs: PackStatus[];
  progress: Record<string, PackProgress | undefined>;
  errors: Record<string, string | undefined>;
  install: (id: string) => void;
  cancel: (id: string) => void;
  remove: (id: string) => void;
};

export const PacksContext = createContext<PacksState>({
  packs: [],
  progress: {},
  errors: {},
  install: () => {},
  cancel: () => {},
  remove: () => {},
});

export const usePacks = () => useContext(PacksContext);
