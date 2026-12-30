import { afterEach, expect, test } from "vitest";

import { useLanguage } from "./i18n.svelte";
import { describe, describeProgress, describeState, isActive, needsPin, share } from "./transfer";
import type { Problem, Transfer } from "./types";

const transfer: Transfer = {
  id: "transfer",
  direction: "send",
  peer: "Phone",
  state: "running",
  is_text: false,
  files_total: 2,
  files_done: 0,
  bytes_total: 10_000_000,
  bytes_done: 4_990_000,
  bytes_per_second: 1_000_000,
  saved: [],
  error: null,
};

const problem = (kind: Problem["kind"]): Problem => ({ kind, detail: "", message: "It broke" });

afterEach(() => useLanguage("en"));

test("says what is on its way, and how far it is", () => {
  expect(describe(transfer)).toBe("2 files to Phone");
  expect(describe({ ...transfer, direction: "receive", is_text: true })).toBe(
    "Text or link from Phone",
  );
  expect(describeProgress(transfer)).toBe("49% · 1 MB/s · 6 seconds left");

  useLanguage("id");
  expect(describe(transfer)).toBe("2 berkas ke Phone");
});

test("explains why a transfer failed", () => {
  const failed = { ...transfer, state: "failed", error: problem("other") } as const;

  expect(describeState(failed)).toBe("Failed: It broke");
  expect(isActive(failed)).toBe(false);
  expect(isActive(transfer)).toBe(true);
});

test("notices when the other device wants a PIN", () => {
  expect(needsPin({ ...transfer, state: "failed", error: problem("pin_needed") })).toBe(true);
  expect(needsPin({ ...transfer, state: "failed", error: problem("wrong_pin") })).toBe(true);
  expect(needsPin({ ...transfer, state: "failed", error: problem("busy") })).toBe(false);
  expect(needsPin(transfer)).toBe(false);
});

test("has a share for an empty transfer too", () => {
  expect(share({ ...transfer, bytes_total: 0, bytes_done: 0 })).toBe(0);
});
