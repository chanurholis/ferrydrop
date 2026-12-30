import { expect, test } from "vitest";

import {
  fileName,
  formatBytes,
  formatSeconds,
  isWebLink,
  looksLike,
  secondsLeft,
  formatPercent,
} from "./format";
import type { Transfer } from "./types";

test("shows sizes with a fitting unit", () => {
  expect(formatBytes(0)).toBe("0 bytes");
  expect(formatBytes(1_500)).toBe("1.5 kB");
  expect(formatBytes(48_300_000)).toBe("48 MB");
  expect(formatBytes(5_000_000_000)).toBe("5 GB");
});

test("shows times with a fitting unit", () => {
  expect(formatSeconds(0)).toBe("1 second");
  expect(formatSeconds(42)).toBe("42 seconds");
  expect(formatSeconds(125)).toBe("2 minutes");
  expect(formatSeconds(5400)).toBe("1.5 hours");
});

test("estimates the time left only when the speed is known", () => {
  const transfer = { bytes_total: 100, bytes_done: 50, bytes_per_second: 10 } as Transfer;

  expect(secondsLeft(transfer)).toBe(5);
  expect(secondsLeft({ ...transfer, bytes_per_second: 0 })).toBeNull();
});

test("finds the file name in paths of every system", () => {
  expect(fileName("/home/user/photo.jpg")).toBe("photo.jpg");
  expect(fileName("C:\\Users\\user\\photo.jpg")).toBe("photo.jpg");
  expect(fileName("/home/user/photos/")).toBe("photos");
});

test("invisible characters do not make a name different", () => {
  expect(looksLike("Mom\u200b's phone", "mom's  phone")).toBe(true);
  expect(looksLike("Mom's phone 2", "Mom's phone")).toBe(false);
});

test("only a single web link counts as a link", () => {
  expect(isWebLink(" https://example.com/?q=1 ")).toBe(true);
  expect(isWebLink("see https://example.com")).toBe(false);
  expect(isWebLink("javascript:alert(1)")).toBe(false);
});

test("shows a percentage that is only complete at the end", () => {
  expect(formatPercent(0.456)).toBe("45%");
  expect(formatPercent(0.999)).toBe("99%");
  expect(formatPercent(1)).toBe("100%");
  expect(formatPercent(1.5)).toBe("100%");
});
