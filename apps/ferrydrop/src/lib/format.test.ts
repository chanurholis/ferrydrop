import { expect, test } from "vitest";

import { fileName, formatBytes, formatSeconds, isWebLink, secondsLeft } from "./format";
import { countFiles, t } from "./i18n";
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

test("only a single web link counts as a link", () => {
  expect(isWebLink(" https://example.com/?q=1 ")).toBe(true);
  expect(isWebLink("see https://example.com")).toBe(false);
  expect(isWebLink("javascript:alert(1)")).toBe(false);
});

test("fills in values and picks the plural", () => {
  expect(t("sendTo", { name: "Phone" })).toBe("Send to Phone");
  expect(countFiles(1)).toBe("1 file");
  expect(countFiles(3)).toBe("3 files");
});
