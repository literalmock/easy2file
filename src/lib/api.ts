import { invoke } from "@tauri-apps/api/core";

export type TargetInfo = {
  ext: string;
  label: string;
  group: string;
  available: boolean;
  requires: string | null;
  /** Pack id to install when not available ("media", "office"). */
  pack: string | null;
  /** True when Low / Good / Ultra High changes the output. */
  quality: boolean;
};

export type Quality = "low" | "good" | "ultra";

export type FileInfo = {
  path: string;
  name: string;
  ext: string;
  size: number;
  kind: string;
  kindLabel: string;
  targets: TargetInfo[];
};

export type Output = { path: string; size: number };

export const inspectFiles = (paths: string[]) =>
  invoke<FileInfo[]>("inspect_files", { paths });

export const thumbnail = (path: string) =>
  invoke<string | null>("thumbnail", { path });

export const convertFile = (path: string, target: string, quality: Quality) =>
  invoke<Output>("convert_file", { path, target, quality });

export const moveOutputs = (paths: string[], dest: string) =>
  invoke<string[]>("move_outputs", { paths, dest });
