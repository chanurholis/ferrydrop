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

  draft.arrived("other");
  expect(draft.isEmpty).toBe(false);

  draft.arrived("first");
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
