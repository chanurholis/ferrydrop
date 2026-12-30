import { language } from "./i18n.svelte";
import type { Transfer } from "./types";

const SIZE_UNITS = ["byte", "kilobyte", "megabyte", "gigabyte", "terabyte"];

/** Returns a size such as "1.5 MB". */
export function formatBytes(bytes: number): string {
  let unit = 0;
  let value = bytes;
  while (value >= 1000 && unit < SIZE_UNITS.length - 1) {
    value /= 1000;
    unit += 1;
  }
  return new Intl.NumberFormat(language(), {
    style: "unit",
    unit: SIZE_UNITS[unit] ?? "byte",
    unitDisplay: unit === 0 ? "long" : "short",
    maximumFractionDigits: value < 10 ? 1 : 0,
  }).format(value);
}

/** Returns a part of a whole such as "45%". It only says 100% when everything is done. */
export function formatPercent(part: number): string {
  return new Intl.NumberFormat(language(), {
    style: "percent",
    maximumFractionDigits: 0,
    roundingMode: "floor",
  }).format(Math.min(1, Math.max(0, part)));
}

/** Returns a time such as "2 minutes". Short times are rounded up, so it never says 0. */
export function formatSeconds(seconds: number): string {
  const [value, unit] =
    seconds < 60
      ? [Math.max(1, Math.ceil(seconds)), "second"]
      : seconds < 3600
        ? [Math.round(seconds / 60), "minute"]
        : [seconds / 3600, "hour"];
  return new Intl.NumberFormat(language(), {
    style: "unit",
    unit,
    unitDisplay: "long",
    maximumFractionDigits: 1,
  }).format(value);
}

/** Returns the time left in seconds, or `null` if it cannot be estimated yet. */
export function secondsLeft(transfer: Transfer): number | null {
  if (transfer.bytes_per_second === 0) {
    return null;
  }
  return Math.max(0, transfer.bytes_total - transfer.bytes_done) / transfer.bytes_per_second;
}

/** Returns the last part of a path from any system. */
export function fileName(path: string): string {
  return path.split(/[\\/]/).findLast((part) => part !== "") ?? path;
}

/** Whether people cannot see a difference between two names. Invisible characters do not count. */
export function looksLike(first: string, second: string): boolean {
  const visible = (name: string) =>
    name
      .replace(/\p{Default_Ignorable_Code_Point}/gu, "")
      .trim()
      .split(/\s+/)
      .join(" ")
      .toLowerCase();
  return visible(first) === visible(second);
}

/** Whether the whole text is one web link. */
export function isWebLink(text: string): boolean {
  return /^https?:\/\/\S+$/.test(text.trim());
}
