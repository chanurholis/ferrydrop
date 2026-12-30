import { expect, test } from "vitest";

import { Draft } from "./draft.svelte";

test("adds every file only once", () => {
  const draft = new Draft();

  draft.addFiles(["/a", "/b"]);
  draft.addFiles(["/b", "/c"]);

  expect(draft.files).toEqual(["/a", "/b", "/c"]);
});

test("keeps the files until they arrive", () => {
  const draft = new Draft();
  draft.addFiles(["/a"]);
  draft.sentAs("first");

  expect(draft.arrived("other")).toEqual([]);
  expect(draft.isEmpty).toBe(false);

  expect(draft.arrived("first")).toEqual(["/a"]);
  expect(draft.isEmpty).toBe(true);
});

test("does not remove files that were added after sending", () => {
  const draft = new Draft();
  draft.addFiles(["/a"]);
  draft.sentAs("first");
  draft.addFiles(["/b"]);

  draft.arrived("first");

  expect(draft.files).toEqual(["/a", "/b"]);
});

test("ignores a text without content", () => {
  const draft = new Draft();
  draft.kind = "text";
  draft.text = "  \n";

  expect(draft.isEmpty).toBe(true);
});

test("keeps the files after a text was sent", () => {
  const draft = new Draft();
  draft.addFiles(["/a"]);
  draft.setText("hello");
  draft.sentAs("first");

  expect(draft.arrived("first")).toEqual([]);

  expect(draft.text).toBe("");
  expect(draft.files).toEqual(["/a"]);
});

test("notices every change of the user", () => {
  const draft = new Draft();
  draft.addFiles(["/a", "/b"]);
  const before = draft.revision;

  draft.removeAllFiles();

  expect(draft.files).toEqual([]);
  expect(draft.revision).toBeGreaterThan(before);
});
