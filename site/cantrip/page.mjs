import { createTheme } from "./manaburn/theme.mjs"
import { printScreen, colors, paper, width, height } from "./strands.mjs"

const theme = createTheme()
const switcher = document.querySelector("#theme")
const modes = ["system", "light", "dark"]
function updateTheme() {
  const next = modes[(modes.indexOf(theme.preference) + 1) % modes.length]
  switcher.dataset.mode = theme.preference
  switcher.title = `Theme is ${theme.preference}. Switch to ${next}.`
  switcher.setAttribute("aria-label", switcher.title)
  switcher.onclick = () => {
    const apply = () => theme.set(next)
    if (document.startViewTransition && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
      document.startViewTransition(apply)
    } else apply()
  }
  switcher.hidden = false
}
theme.subscribe(updateTheme)
updateTheme()

function animate(canvas, button) {
  const context = canvas.getContext("2d", { alpha: false })
  if (!context) return
  const reduced = matchMedia("(prefers-reduced-motion: reduce)")
  const draw = printScreen()
  const paletteFor = inks => new Uint32Array(Uint8Array.from(inks.flatMap(rgb =>
    [rgb >> 16, rgb >> 8, rgb, 255])).buffer)
  const palettes = { light: paletteFor(paper), dark: paletteFor(colors) }
  const frame = context.createImageData(width, height)
  const pixels = new Uint32Array(frame.data.buffer)
  let paused = reduced.matches, visible = false, elapsed = 0, last = 0, request

  function render() {
    const dots = draw(elapsed / 1000)
    const palette = palettes[theme.resolved]
    for (let i = 0; i < pixels.length; i++) pixels[i] = palette[dots[i]]
    context.putImageData(frame, 0, 0)
    canvas.hidden = false
  }
  theme.subscribe(render)
  render()
  function paint(now) {
    if (now - last >= 1000 / 24) {
      elapsed += Math.min(80, now - last)
      last = now
      render()
    }
    request = requestAnimationFrame(paint)
  }

  function update() {
    cancelAnimationFrame(request)
    button.setAttribute("aria-label", paused ? "Play animation" : "Pause animation")
    if (visible && !paused && !document.hidden) request = requestAnimationFrame(paint)
  }
  button.hidden = false
  button.onclick = () => { paused = !paused; update() }
  reduced.onchange = () => { paused = reduced.matches; update() }
  document.addEventListener("visibilitychange", update)
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting
    update()
  }).observe(canvas.parentElement)
}

function player(video) {
  const error = document.querySelector(".player [role=status]")
  video.onerror = () => { error.hidden = false }
  video.onplaying = () => { error.hidden = true }
  document.querySelector(".retry").onclick = () => {
    video.load()
    video.play().catch(() => { error.hidden = false })
  }
  video.closest("details").ontoggle = event => { if (!event.target.open) video.pause() }
}

function sample(audio) {
  const transport = document.querySelector(".transport")
  const listen = transport.querySelector(".listen")
  const seek = transport.querySelector("input")
  const clock = transport.querySelector("time")
  const bars = transport.querySelectorAll(".wave path")
  const phrases = [...document.querySelectorAll("blockquote [data-at]")]
  const problem = document.querySelector(".problem")
  const format = seconds => "0:" + String(Math.floor(seconds)).padStart(2, "0")
  function update() {
    const playing = !audio.paused
    listen.setAttribute("aria-label", playing ? "Pause sample" : "Play sample")
    listen.classList.toggle("playing", playing)
    const duration = audio.duration || Number(seek.max)
    seek.value = audio.currentTime
    seek.setAttribute("aria-valuetext", `${format(audio.currentTime)} of ${format(duration)}`)
    clock.textContent = format(audio.currentTime || duration)
    const current = phrases.findLast(phrase => audio.currentTime >= Number(phrase.dataset.at))
    phrases.forEach(phrase => phrase.classList.toggle("speaking", playing && current === phrase))
    const end = bars.length * audio.currentTime / duration
    bars.forEach((bar, i) => bar.classList.toggle("played", i < end))
  }
  // Load this short WAV once, on demand. A blob can seek even on hosts
  // that ignore byte ranges. Native controls keep the original URL without JS.
  const url = audio.src
  let loading
  function prepare() {
    if (!loading) {
      loading = fetch(url).then(response => {
        if (!response.ok) throw Error("Sample unavailable")
        return response.blob()
      }).then(blob => {
        audio.src = URL.createObjectURL(blob)
        audio.preload = "auto"
        audio.load()
      })
    }
    return loading
  }
  function failed() {
    if (audio.src.startsWith("blob:")) URL.revokeObjectURL(audio.src)
    loading = undefined
    problem.hidden = false
    listen.removeAttribute("aria-busy")
    update()
  }
  listen.onclick = async () => {
    if (!audio.paused) return audio.pause()
    problem.hidden = true
    listen.setAttribute("aria-busy", "true")
    try { await prepare(); await audio.play() }
    catch (error) { if (error.name !== "AbortError") failed() }
    finally { listen.removeAttribute("aria-busy") }
  }
  audio.onloadedmetadata = () => { problem.hidden = true; seek.max = audio.duration; update() }
  audio.onerror = failed
  audio.ontimeupdate = audio.onplay = audio.onpause = audio.onended = update
  seek.oninput = async () => {
    const time = Number(seek.value)
    try {
      await prepare()
      audio.currentTime = time
      update()
    } catch { failed() }
  }
  const launch = document.querySelector('a[href="#demo"]')
  launch.onclick = event => {
    if (!event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey && audio.paused) listen.click()
  }
  if (location.hash === "#indicator") document.querySelector("#indicator").open = true
  audio.hidden = true
  transport.hidden = false
  update()

  const copy = document.querySelector(".copy")
  const message = copy.querySelector("span")
  const selected = () => document.querySelector(".modes input:checked").value
  function choose() {
    delete copy.dataset.feedback
    copy.hidden = selected() === "audio"
    message.textContent = "Copy text"
  }
  document.querySelector(".modes").onchange = choose
  choose()
  copy.onclick = async () => {
    const mode = selected()
    const result = document.querySelector(`[data-mode="${mode}"]`)
    try {
      await navigator.clipboard.writeText(result.textContent)
      if (selected() === mode) {
        message.textContent = "Copied"
        copy.dataset.feedback = "copied"
      }
    } catch {
      if (selected() !== mode) return
      copy.dataset.feedback = "manual"
      window.getSelection().selectAllChildren(result)
      message.textContent = "Text selected. Copy manually."
    }
  }
}

const audio = document.querySelector("audio")
if (audio) sample(audio)
const dialog = document.querySelector("dialog")
if (dialog.showModal) {
  for (const link of document.querySelectorAll('a[href$=".png"]')) {
    const img = link.querySelector("img")
    if (!img) continue
    link.onclick = event => {
      if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return
      event.preventDefault()
      Object.assign(dialog.querySelector("img"), { src: link.href, alt: img.alt })
      dialog.showModal()
    }
  }
  dialog.onclick = event => { if (event.target === dialog) dialog.close() }
  dialog.querySelector("button").onclick = () => dialog.close()
}

const video = document.querySelector("video")
if (video) player(video)
const canvas = document.querySelector("canvas")
if (canvas) animate(canvas, document.querySelector(".print button"))
