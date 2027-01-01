// The buttons already lead to the newest release. This makes them download its
// installer right away, and says so while there is no release yet.
async function showRelease() {
  const answer = await fetch(
    "https://api.github.com/repos/dobbiemastergo-wq/Packyard/releases/latest",
  );
  const buttons = document.querySelectorAll("[data-download]");
  const notes = document.querySelectorAll("[data-release]");
  if (answer.status === 404) {
    for (const button of buttons) {
      button.textContent = "See it on GitHub";
      button.href = "https://github.com/dobbiemastergo-wq/Packyard";
    }
    for (const note of notes) note.textContent = "The first version comes out soon";
    return;
  }
  if (!answer.ok) return;
  const release = await answer.json();
  const installer = release.assets.find((file) => file.name.endsWith("-setup.exe"));
  if (!installer) return;
  for (const button of buttons) button.href = installer.browser_download_url;
  const size = (installer.size / 1e6).toFixed(0);
  for (const note of notes) {
    note.textContent = `Version ${release.tag_name.replace(/^v/, "")}, ${size} MB. Free and open source`;
  }
}

showRelease().catch(() => {}); // Without an answer, the page works as it is.

// The clip plays by itself, except for who wants no animations. They can still press play.
if (!matchMedia("(prefers-reduced-motion: reduce)").matches) {
  for (const video of document.querySelectorAll("video")) {
    video.muted = true;
    video.play().catch(() => {}); // The browser may say no, and then the picture stays.
  }
}
