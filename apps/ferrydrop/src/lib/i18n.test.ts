import { afterEach, expect, test } from "vitest";

import { formatBytes, formatSeconds } from "./format";
import { countFiles, explain, t, useLanguage } from "./i18n.svelte";
import type { Problem } from "./types";

const problem: Problem = {
  kind: "not_a_folder",
  detail: "/tmp/a",
  message: "/tmp/a is not a folder",
};

afterEach(() => useLanguage("en"));

test("fills in values and picks the plural", () => {
  expect(t("sendTo", { name: "Phone" })).toBe("Send to Phone");
  expect(countFiles(1)).toBe("1 file");
  expect(countFiles(3)).toBe("3 files");
});

test("speaks Indonesian", () => {
  useLanguage("id");

  expect(t("sendTo", { name: "Phone" })).toBe("Kirim ke Phone");
  expect(countFiles(3)).toBe("3 berkas");
  expect(formatBytes(1_500)).toBe("1,5 kB");
  expect(formatSeconds(125)).toBe("2 menit");
});

test("explains problems in the language of the user", () => {
  expect(explain(problem)).toBe("/tmp/a is not a folder");

  useLanguage("id");
  expect(explain(problem)).toBe("/tmp/a bukan folder");
});

test("shows errors that are not from the app as they are", () => {
  expect(explain(new Error("no connection"))).toBe("Error: no connection");
});
