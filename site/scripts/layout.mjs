// Render shared chrome and the player at build time. Reading, navigating,
// switching screenshots and playing the clip all work without JavaScript.
const repo = "https://github.com/misty-step/cantrip"
const paths = {
  play: "M6 4l13 8-13 8Z",
  pause: "M8 5v14m8-14v14",
  arrow: "M5 12h14m-6-6 6 6-6 6",
  up: "M12 20V4m-7 7 7-7 7 7",
  code: "m8 6-6 6 6 6m8-12 6 6-6 6M14 3l-4 18",
  copy: "M9 9h12v12H9zM15 6V3H3v12h3",
  save: "M12 3v12m-5-5 5 5 5-5M3 15v6h18v-6",
  light: "M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5M17 12a5 5 0 1 1-10 0 5 5 0 1 1 10 0",
  dark: "M20 15A9 9 0 0 1 9 4a9 9 0 1 0 11 11Z",
  voice: "M2 10v4m5-8v12m5-16v20m5-14v8m5-6v4",
  layers: "m2 8 10-5 10 5-10 5Zm0 5 10 5 10-5M2 18l10 5 10-5",
  history: "M3 4v6h6M3 10a9 9 0 1 1 1 7m8-10v6l4 2",
  star: "M12 1q0 11 11 11-11 0-11 11Q12 12 1 12 12 12 12 1Z",
  close: "m5 5 14 14M5 19 19 5",
}
const icon = name => `<svg aria-hidden="true" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.75"><path d="${paths[name]}"/></svg>`

export function layout(html, file) {
  const home = file === "index.html" ? "" : "index.html"
  const link = (to, label) => `<a href="${to}"${file === to ? ' aria-current="page"' : ""}>${label}</a>`
  const nav = `<header id="top">
    <div class="wrap bar">
      <a class="brand" href="${home || '#top'}"><img src="mark.svg" width="34" height="34" alt="">Cantrip</a>
      <nav aria-label="Main">
        ${link(home + "#guide", "Guide")}
        ${link("compare.html", "Why Cantrip?")}
        ${link("releases.html", "Releases")}
      </nav>
      <div class="tools">
        <button id="theme" hidden aria-label="Change theme">
          <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true"><circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="1.8"/><path fill="currentColor" d="M12 3a9 9 0 0 1 0 18Z"/></svg>
          ${icon("light")}${icon("dark")}
        </button>
        <a class="source" href="${repo}" aria-label="Cantrip on GitHub">GitHub</a>
      </div>
    </div>
  </header>`
  const footer = `<footer>
    <div class="wrap">
      <div class="links">
        <a class="brand" href="https://mistystep.io">${icon("star")} Misty Step</a>
        <a href="${repo}">GitHub</a>
        <a href="${repo}/tree/master/docs">Documentation</a>
        <a href="${repo}/issues">Report an issue</a>
        <a href="#top">Back to top ${icon("up")}</a>
      </div>
      <div class="signature" aria-hidden="true">Cantrip${icon("star")}</div>
    </div>
  </footer>
  <dialog aria-label="Desktop preview"><button aria-label="Close preview" autofocus>${icon("close")}</button><img alt=""></dialog>
  <script type="module" src="page.mjs"></script>`
  const player = `<div class="player">
    <video width="640" height="256" aria-label="Cantrip recording, switching from Audio to Clean, transcribing, editing and saving a second take as audio" playsinline controls muted preload="none" poster="listening.png" src="cantrip-hud.mp4"></video>
    <p role="status" hidden>The preview couldn’t play. <a href="listening.png">View the still frame</a> or <button class="retry">try again</button>.</p>
  </div>`
  const base = file === "404.html" ? "/" : ""
  return html.replace('<meta name="color-scheme" content="light dark">', `<meta name="color-scheme" content="light dark">
  <script src="${base}manaburn/theme-init.js"></script>
  <link rel="preload" href="${base}manaburn/fonts/instrument-serif-latin-400-normal.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="preload" href="${base}manaburn/fonts/ibm-plex-sans-latin-400-normal.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="stylesheet" href="${base}manaburn/umber-gable.css">`)
    .replace("<!-- masthead -->", nav).replace("<!-- footer -->", footer)
    .replace("<!-- player -->", player).replace(/<!-- icon:(\w+) -->/g, (_, name) => icon(name))
}
