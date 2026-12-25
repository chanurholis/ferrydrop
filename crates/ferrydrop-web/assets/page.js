"use strict";

const target = document.currentScript.dataset.upload;
const input = document.getElementById("files");
const list = document.getElementById("uploads");

input.addEventListener("change", async () => {
  const files = [...input.files];
  // Without this, choosing the same file again would do nothing.
  input.value = "";
  // One after another, so that a phone does not have to read many large files at once.
  for (const file of files) {
    await upload(file);
  }
});

function upload(file) {
  const entry = document.createElement("li");
  const name = document.createElement("span");
  const state = document.createElement("small");
  const progress = document.createElement("progress");
  name.textContent = file.name;
  progress.max = 1;
  progress.value = 0;
  progress.setAttribute("aria-label", file.name);
  entry.append(name, " ", state, progress);
  list.prepend(entry);

  return new Promise((resolve) => {
    const request = new XMLHttpRequest();
    const finish = (text) => {
      state.textContent = text;
      progress.remove();
      resolve();
    };
    request.upload.addEventListener("progress", (event) => {
      progress.value = event.total ? event.loaded / event.total : 1;
    });
    request.addEventListener("load", () => {
      finish(request.status === 201 ? "Sent" : `Failed: ${request.responseText || request.status}`);
    });
    request.addEventListener("error", () => finish("Failed: the connection was closed"));
    request.open("PUT", target + encodeURIComponent(file.name));
    request.setRequestHeader("X-Modified", String(file.lastModified));
    request.send(file);
  });
}
