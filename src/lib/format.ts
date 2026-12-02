export function formatBytes(bytes: number): string {
  if (bytes < 1000) return `${bytes} bytes`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1000;
  let i = 0;
  while (value >= 1000 && i < units.length - 1) {
    value /= 1000;
    i++;
  }
  return `${value >= 100 ? value.toFixed(0) : value.toFixed(1)} ${units[i]}`;
}

/** Shorten long names in the middle so the extension stays visible. */
export function middleTruncate(name: string, max = 28): string {
  if (name.length <= max) return name;
  const keep = max - 1;
  const head = Math.ceil(keep * 0.6);
  return `${name.slice(0, head)}…${name.slice(name.length - (keep - head))}`;
}

const plurals: Record<string, [string, string]> = {
  Image: ["image", "images"],
  Video: ["video", "videos"],
  Audio: ["audio file", "audio files"],
  PDF: ["PDF", "PDFs"],
  Document: ["document", "documents"],
  Spreadsheet: ["spreadsheet", "spreadsheets"],
  Presentation: ["presentation", "presentations"],
  File: ["file", "files"],
};

export function countLabel(n: number, kindLabel: string): string {
  const [one, many] = plurals[kindLabel] ?? ["file", "files"];
  return `${n} ${n === 1 ? one : many}`;
}
