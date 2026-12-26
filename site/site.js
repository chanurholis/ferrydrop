// The website can be newer than the last release, and a new release gets its packages some minutes
// later. So every button leads to the newest release that has its file. Without an answer from GitHub,
// the buttons lead to the list of all files.
const url =
  "https://api.github.com/repos/chanurholis/ferrydrop/releases?per_page=20";

function findFile(releases, pattern) {
  for (const { tag_name: tag, assets } of releases) {
    const version = tag.replace(/^v/, "");
    const file = assets.find(
      ({ name }) => name === pattern.replace("{version}", version),
    );
    if (file) return { version, file };
  }
  return null;
}

async function updateButtons() {
  const response = await fetch(url);
  if (!response.ok) return;
  const releases = (await response.json()).filter(
    ({ prerelease }) => !prerelease,
  );

  for (const link of document.querySelectorAll("a[data-file]")) {
    const found = findFile(releases, link.dataset.file);
    if (found) {
      link.href = found.file.browser_download_url;
    } else {
      const note = document.createElement("p");
      note.textContent = "Coming with the next version";
      link.replaceWith(note);
    }
  }

  const newest = findFile(releases, "FerryDrop_{version}_amd64.deb");
  if (!newest) return;
  for (const element of document.querySelectorAll("[data-version]")) {
    element.textContent = `Version ${newest.version}.`;
  }
}

updateButtons().catch(() => {});

// Browsers only allow this on secure pages.
if (navigator.clipboard) {
  for (const button of document.querySelectorAll("button[data-copy]")) {
    button.hidden = false;
    button.addEventListener("click", async () => {
      await navigator.clipboard.writeText(
        document.getElementById(button.dataset.copy).textContent,
      );
      button.textContent = "Copied";
      setTimeout(() => (button.textContent = "Copy"), 2000);
    });
  }
}
