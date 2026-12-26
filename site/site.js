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
      const size = `${Math.max(1, Math.round(found.file.size / 1e6))} MB`;
      const details = link.querySelector("[data-details]");
      link.href = found.file.browser_download_url;
      details.textContent = [
        details.dataset.details,
        `version ${found.version}`,
        size,
      ]
        .filter(Boolean)
        .join(", ")
        .replace(/^v/, "V");
    } else {
      // Help for a file that does not exist yet would only be in the way.
      const entry = link.closest("li");
      const note = document.createElement("p");
      note.textContent = "Coming with the next version";
      entry?.querySelector("[data-help]")?.remove();
      entry?.classList.add("later");
      link.replaceWith(note);
    }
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

// The ferry sails to the chosen device. Without this script, it waits on the route to the iPhone.
const chart = document.querySelector(".chart");
const ferry = chart.querySelector(".ferry");
const stillness = matchMedia("(prefers-reduced-motion: reduce)");
let voyage = 0;

function sail(device) {
  const route = chart.querySelector(`[data-route="${device}"]`);
  const length = route.getTotalLength();
  const duration = stillness.matches ? 0 : 1800;
  const start = performance.now();
  cancelAnimationFrame(voyage);

  function move(now) {
    const time = duration
      ? Math.min(1, Math.max(0, now - start) / duration)
      : 1;
    const eased = time * time * (3 - 2 * time);
    // The ferry is 88 units long. It starts beside the pier and stops before the island.
    const position = 50 + (length - 100) * eased;
    const { x, y } = route.getPointAtLength(position);
    const ahead = route.getPointAtLength(position + 1);
    const angle = (Math.atan2(ahead.y - y, ahead.x - x) * 180) / Math.PI;
    ferry.setAttribute("transform", `translate(${x} ${y}) rotate(${angle})`);
    if (time < 1) voyage = requestAnimationFrame(move);
  }
  move(start);
}

chart.addEventListener("change", ({ target }) => sail(target.value));
// Browsers can keep the choice when the page is loaded again.
sail(chart.querySelector("input:checked").value);
