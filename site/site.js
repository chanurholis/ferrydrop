// The release workflow changes this number. It must stay on one line with its comment.
const version = "0.2.0"; // x-release-please-version

const files = `https://github.com/chanurholis/ferrydrop/releases/download/v${version}/`;

for (const link of document.querySelectorAll("a[data-file]")) {
  link.href = files + link.dataset.file.replace("{version}", version);
}

for (const element of document.querySelectorAll("[data-version]")) {
  element.textContent = `Version ${version}.`;
}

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
