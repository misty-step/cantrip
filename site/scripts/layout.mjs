// Render kit icons, navigation and media at build time for script-free visits.
import { ICONS } from "../cantrip/manaburn/icons.mjs"

const repo = "https://github.com/misty-step/cantrip"
function icon(name) {
  const shapes = ICONS[name].map(([tag, attrs]) => {
    const values = Object.entries(attrs).map(([key, value]) => `${key}="${value}"`)
    return `<${tag} ${values.join(" ")}/>`
  })
  return `<svg aria-hidden="true" viewBox="0 0 16 16" width="16" height="16">${shapes.join("")}</svg>`
}

export function layout(html, file) {
  // A 404 can be served at any depth.
  const base = file === "404.html" ? "/" : ""
  const home = file === "index.html" ? "" : base + "index.html"
  const link = (to, label, pill = false) => `<a href="${to}"${pill ? ` class="mb-pill${file === to ? "" : " mb-pill-secondary"}"` : ""}${file === to ? ' aria-current="page"' : ""}>${label}</a>`
  const nav = `<header id="top">
    <div class="wrap bar">
      <a class="brand" href="${home || '#top'}"><img src="${base}currents.svg" width="40" height="40" alt="">Cantrip</a>
      <nav aria-label="Main">
        ${link(home + "#guide", "Guide")}
        ${link(base + "compare.html", "Why Cantrip?")}
        ${link(base + "releases.html", "Releases")}
      </nav>
      <div class="tools">
        <button id="theme" class="mb-pill mb-pill-ghost mb-icon" hidden aria-label="Change theme">
          ${icon("system")}${icon("light")}${icon("dark")}
        </button>
        <a class="mb-pill mb-pill-secondary source" href="${repo}" aria-label="Cantrip on GitHub"><span>GitHub</span></a>
      </div>
    </div>
  </header>`
  const footer = `<footer>
    <div class="wrap">
      <div class="colophon">
        <div>
          <h2 class="mb-display">Write with <em>your voice.</em></h2>
          <p>Open-source dictation for macOS and Linux.</p>
          <a class="mb-pill" href="${base}releases.html">Download Cantrip</a>
        </div>
        <nav aria-label="Cantrip">
          <a href="${home}#demo">Try the sample</a>
          <a href="${home}#guide">Explore the app</a>
          <a href="${home}#get">Build from source</a>
          <a href="${base}compare.html">Why Cantrip?</a>
          <a href="${base}releases.html">Releases</a>
        </nav>
        <nav aria-label="Resources">
          <a href="${repo}/tree/master/docs">Documentation</a>
          <a href="${repo}/blob/master/docs/cantrip-agents.md">Agent setup</a>
          <a href="${repo}/issues">Report an issue</a>
          <a class="source" href="${repo}">GitHub</a>
        </nav>
      </div>
      <div class="signature" aria-hidden="true">
        <span>Cantrip</span>
        <div class="flourish">
          <img src="${base}horizon.png" width="960" height="248" alt="" loading="lazy">
          <canvas class="voice" width="960" height="248" hidden></canvas>
        </div>
      </div>
      <div class="imprint">
        <a href="https://mistystep.io">Made by Misty Step</a>
        <nav aria-label="Policies and contact">
          ${link(base + "terms.html", "Terms of Service")}
          ${link(base + "privacy.html", "Privacy")}
          <a href="mailto:hello@mistystep.io">Contact</a>
        </nav>
        <a href="#top">Back to top <span aria-hidden="true">↑</span></a>
      </div>
    </div>
  </footer>
  <dialog aria-label="Desktop preview"><button class="mb-pill mb-icon" aria-label="Close preview" autofocus>${icon("x")}</button><img alt=""></dialog>
  <script type="module" src="${base}signal.mjs"></script>
  <script type="module" src="${base}page.mjs"></script>`
  const player = `<div class="player">
    <video width="640" height="256" aria-label="Cantrip recording, switching from Audio to Clean, transcribing, editing and saving a second take as audio" playsinline controls muted preload="none" poster="listening.png" src="cantrip-hud.mp4"></video>
    <div class="clip-controls" hidden>
      <button class="mb-pill mb-icon mb-pill-ghost" aria-label="Play recording indicator">${icon("play")}${icon("pause")}</button>
      <div class="mb-range"><input aria-label="Seek in recording indicator" type="range" min="0" value="0" step="0.05" disabled></div>
      <time>0:00</time>
    </div>
    <p role="status" hidden>Video unavailable. <a href="listening.png">View the still frame</a> or <button class="retry">try again</button>.</p>
  </div>`
  return html.replace('<meta name="color-scheme" content="light dark">', `<meta name="color-scheme" content="light dark">
  <script src="${base}manaburn/theme-init.js"></script>
  <link rel="preload" href="${base}manaburn/fonts/instrument-serif-latin-400-normal.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="preload" href="${base}manaburn/fonts/instrument-serif-latin-400-italic.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="preload" href="${base}manaburn/fonts/ibm-plex-sans-latin-400-normal.woff2" as="font" type="font/woff2" crossorigin>
  <link rel="preload" href="${base}manaburn/fonts/ibm-plex-sans-latin-500-normal.woff2" as="font" type="font/woff2" crossorigin>
  ${file === "index.html" ? '<link rel="preload" href="manaburn/fonts/ibm-plex-mono-latin-400-normal.woff2" as="font" type="font/woff2" crossorigin>' : ""}
  ${["manaburn/motion", "manaburn/range", "manaburn/springs", "manaburn/theme", "strands"]
    .map(module => `<link rel="modulepreload" href="${base}${module}.mjs">`).join("\n  ")}
  <link rel="stylesheet" href="${base}manaburn/manaburn.css">
  <link rel="stylesheet" href="${base}manaburn/primitives.css">
  <link rel="stylesheet" href="${base}manaburn/feedback.css">`)
    .replace("<!-- policies -->", `<nav aria-label="Policies">
      ${link("privacy.html", "Privacy", true)}${link("terms.html", "Terms of Service", true)}
    </nav>
    <div class="policy-print" aria-hidden="true"></div>`)
    .replace('<html lang="en">', '<html lang="en" class="mb mb-feedback">')
    .replace("<!-- masthead -->", nav).replace("<!-- footer -->", footer)
    .replace("<!-- player -->", player).replace(/<!-- icon:(\w+) -->/g, (_, name) => icon(name))
}
