// First-party usage counts and error reports for this site. Beacons go to
// this site's own /api/t, which forwards a closed set of fields. No cookies,
// storage or third-party scripts. Global Privacy Control and Do Not Track
// turn it off.
const off = location.origin !== "https://cantrip.mistystep.io" ||
  document.querySelector('meta[name="cantrip-site-release"]')?.content === "cantrip-site@preview" ||
  navigator.globalPrivacyControl === true || navigator.doNotTrack === "1"
// A missing page can be served at an arbitrary, potentially private path.
const path = document.querySelector("main.missing") ? "/404" : location.pathname

function send(event, fields = {}) {
  if (off) return
  const body = JSON.stringify({ event, path, ...fields })
  try {
    if (navigator.sendBeacon?.("/api/t", body)) return
    fetch("/api/t", { method: "POST", body, keepalive: true, credentials: "omit" }).catch(() => {})
  } catch {}
}

const referrer = (() => {
  try { return document.referrer && new URL(document.referrer).hostname } catch { return "" }
})()
send("$pageview", referrer && referrer !== location.hostname ? { referrer } : {})
if (/^\/releases(\.html)?$/.test(path)) send("releases_viewed")

const downloads = [
  [/apple-darwin\.zip$/, "mac"],
  [/linux-gnu\.tar\.gz$/, "linux"],
  [/\/SHA256SUMS$/, "checksums"],
  [/\/INSTALL\.md$/, "install_guide"],
  [/\/provenance\.json$/, "provenance"],
  [/\/releases\/tag\//, "release_notes"],
  [/\/misty-step\/cantrip\/releases$/, "all_releases"],
  [/\/review\.wav$/, "sample_audio"],
]
document.addEventListener("click", event => {
  const link = event.target.closest?.("a[href]")
  if (!link) return
  let target = downloads.find(([pattern]) => pattern.test(link.href.split(/[?#]/)[0]))?.[1]
  if (!target && /\/releases(\.html)?$/.test(link.pathname) && /download/i.test(link.textContent)) target = "releases_page"
  if (target) send("download_clicked", { target })
}, true)

// Media events don't bubble, so listen while capturing. Count the first play.
const played = new Set()
document.addEventListener("play", event => {
  const media = event.target.tagName === "AUDIO" ? "voice_sample" : event.target.tagName === "VIDEO" ? "indicator_clip" : null
  if (!media || played.has(media)) return
  played.add(media)
  send("sample_played", { media })
}, true)

// Only the error type and a same-origin script position. Never the message,
// which can carry whatever a visitor typed or a URL held.
let reported = 0
function report(error, file = "", line, column) {
  if (reported++ >= 5) return
  let name = "Error"
  try { if (/^\w{1,40}$/.test(error?.name)) name = error.name } catch {}
  let script
  try { script = file && new URL(file).origin === location.origin ? new URL(file).pathname : undefined } catch {}
  send("error", { error: { type: name, file: script, line, column } })
}
addEventListener("error", event => report(event.error, event.filename, event.lineno, event.colno))
addEventListener("unhandledrejection", event => {
  const reason = event.reason
  report(reason instanceof Error ? reason : { name: "UnhandledRejection" })
})
