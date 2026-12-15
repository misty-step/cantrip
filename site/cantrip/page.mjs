import { createSwapper, mountSegment } from "./manaburn/motion.mjs"
import { mountRange } from "./manaburn/range.mjs"
import { createTheme, THEME_MODES as modes } from "./manaburn/theme.mjs"
import { printScreen, colors, paper, width, height } from "./strands.mjs"

const theme = createTheme()
const switcher = document.querySelector("#theme")
const previews = [...document.querySelectorAll('a[href$=".png"] img')].map(img => ({
  img, original: img.getAttribute("src"),
}))
function updateTheme() {
  const next = modes[(modes.indexOf(theme.preference) + 1) % modes.length]
  switcher.dataset.mode = theme.preference
  switcher.title = `Theme is ${theme.preference}. Switch to ${next}.`
  switcher.setAttribute("aria-label", switcher.title)
  switcher.onclick = () => {
    const apply = () => theme.set(next)
    if (document.startViewTransition && !matchMedia("(prefers-reduced-motion: reduce)").matches) {
      // A second click can legitimately supersede a pending theme change.
      document.startViewTransition(apply).ready.catch(error => {
        if (error.name !== "AbortError") throw error
      })
    } else apply()
  }
  const enlarged = document.querySelector("dialog[open] img")
  for (const { img, original } of previews) {
    const src = theme.resolved === "light" ? original.replace(".png", "-light.png") : original
    const anchor = img.closest("a")
    if (enlarged?.src === anchor.href) enlarged.src = src
    img.src = anchor.href = src
  }
  switcher.hidden = false
}
theme.subscribe(updateTheme)
updateTheme()

async function animate(print) {
  const canvas = print.querySelector(".voice")
  const button = print.querySelector("button")
  const context = canvas.getContext("2d")
  if (!context) return
  const reduced = matchMedia("(prefers-reduced-motion: reduce)")
  const draw = printScreen()
  const paletteFor = inks => new Uint32Array(Uint8Array.from(inks.flatMap((rgb, i) =>
    [rgb >> 16, rgb >> 8, rgb, i ? 255 : 0])).buffer)
  const palettes = { light: paletteFor(paper), dark: paletteFor(colors) }
  const frame = context.createImageData(width, height)
  const pixels = new Uint32Array(frame.data.buffer)
  const peaks = Array.from(document.querySelectorAll(".wave path"), bar => Number(bar.dataset.peak))
  let paused = reduced.matches, visible = false, elapsed = 0, last = 0, request
  let current, pressure = 0

  function render() {
    // Use the same sample envelope as the seek control, including after a seek.
    const bin = audio && !audio.paused ? Math.floor(peaks.length * audio.currentTime / audio.duration) : -1
    const dots = draw(elapsed / 1000, pressure, peaks[bin])
    const palette = palettes[theme.resolved]
    for (let i = 0; i < pixels.length; i++) pixels[i] = palette[dots[i]]
    context.putImageData(frame, 0, 0)
  }
  theme.subscribe(render)
  render()
  canvas.hidden = false
  print.querySelector("picture").hidden = true
  function paint(now) {
    if (now - last >= 1000 / 24) {
      elapsed += Math.min(80, now - last)
      last = now
      pressure *= .94
      render()
    }
    request = requestAnimationFrame(paint)
  }

  function update() {
    cancelAnimationFrame(request)
    button.setAttribute("aria-label", paused ? "Play animation" : "Pause animation")
    current?.pause(paused || !visible || document.hidden)
    if (visible && !paused && !document.hidden) request = requestAnimationFrame(paint)
  }
  button.hidden = false
  button.onclick = () => { paused = !paused; update() }
  reduced.onchange = () => { paused = reduced.matches; update() }
  document.addEventListener("visibilitychange", update)
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting
    update()
  }).observe(print)

  // The foreground stays readable on browsers without a WebGL2 field.
  const { mountField } = await import("./manaburn/field.mjs")
  const box = print.querySelector(".current")
  current = mountField(box, box.querySelector("canvas"), theme.resolved)
  current.setForm("currents")
  current.tune({ cell: 5, count: 2, speed: .45, dot: .68 })
  theme.subscribe(({ resolved }) => current.setTheme(resolved))
  function touch(event) {
    if (paused || event.target.closest("button")) return
    const { left, top } = box.getBoundingClientRect()
    const x = event.clientX - left, y = event.clientY - top
    if (event.type === "pointerdown") current.poke(x, y)
    else current.pointer(x, y)
    pressure = 1
  }
  print.addEventListener("pointermove", touch)
  print.addEventListener("pointerdown", touch)
  print.addEventListener("pointerleave", current.leave)
  update()
}

const format = seconds => "0:" + String(Math.floor(seconds)).padStart(2, "0")

// A short clip can seek from a blob even on hosts that ignore byte ranges.
// Fetch only on interaction. Native controls keep the URL without scripts.
function bindTransport(media, button, seek, problem, update) {
  const url = media.src
  let loading
  function prepare() {
    loading ??= fetch(url).then(response => {
      if (!response.ok) throw Error("Media unavailable")
      return response.blob()
    }).then(blob => {
      media.src = URL.createObjectURL(blob)
      media.preload = "auto"
      media.load()
    })
    return loading
  }
  function failed() {
    if (media.src.startsWith("blob:")) URL.revokeObjectURL(media.src)
    loading = undefined
    problem.hidden = false
    update()
  }
  media.onerror = failed
  media.onloadedmetadata = () => { problem.hidden = true; seek.max = media.duration; update() }
  media.ontimeupdate = media.onplay = media.onpause = media.onended = update
  button.onclick = async () => {
    if (!media.paused) return media.pause()
    if (button.hasAttribute("aria-busy")) return
    problem.hidden = true
    button.setAttribute("aria-busy", "true")
    try { await prepare(); await media.play() }
    catch (error) { if (error.name !== "AbortError") failed() }
    finally { button.removeAttribute("aria-busy") }
  }
  seek.oninput = async () => {
    const time = Number(seek.value)
    try {
      await prepare()
      media.currentTime = time
      update()
    } catch { failed() }
  }
}

// Keep the native controls until the separate transport can take over.
// The recording indicator needs the whole frame, especially on phones.
function player(video) {
  const error = document.querySelector(".player [role=status]")
  const controls = document.querySelector(".clip-controls")
  const toggle = controls.querySelector("button")
  const seek = controls.querySelector("input")
  const clock = controls.querySelector("time")
  const range = mountRange(seek)
  function update() {
    toggle.setAttribute("aria-label", video.paused ? "Play recording indicator" : "Pause recording indicator")
    clock.textContent = format(video.currentTime)
    seek.disabled = !Number.isFinite(video.duration)
    if (!seek.disabled) {
      seek.value = video.currentTime
      range.sync()
      seek.setAttribute("aria-valuetext", `${format(video.currentTime)} of ${format(video.duration)}`)
    }
  }
  bindTransport(video, toggle, seek, error, update)
  // A first play can still be loading when the visitor chooses a still.
  const pauseIfHidden = () => { if (!document.querySelector("#clip").checked) video.pause() }
  video.closest(".monitor").addEventListener("change", pauseIfHidden)
  video.addEventListener("play", pauseIfHidden)
  video.onclick = document.querySelector(".retry").onclick = () => toggle.click()
  video.controls = false
  controls.hidden = false
  update()
}

function enableCopy(button, getSource) {
  const message = button.querySelector("span")
  const label = message.textContent
  function reset() {
    delete button.dataset.feedback
    message.textContent = label
    button.hidden = !getSource()
  }
  button.onclick = async () => {
    const source = getSource()
    try {
      await navigator.clipboard.writeText(source.textContent)
      if (source !== getSource()) return
      message.textContent = "Copied"
      button.dataset.feedback = "copied"
    } catch {
      if (source !== getSource()) return
      button.dataset.feedback = "manual"
      window.getSelection().selectAllChildren(source)
      message.textContent = "Text selected. Copy manually."
    }
  }
  reset()
  return reset
}

for (const button of document.querySelectorAll("details .copy")) {
  enableCopy(button, () => button.closest("details").querySelector("code"))
}

function sample(audio) {
  const transport = document.querySelector(".transport")
  const listen = transport.querySelector(".listen")
  const seek = transport.querySelector("input")
  const clock = transport.querySelector("time")
  const bars = transport.querySelectorAll(".wave path")
  const phrases = [...document.querySelectorAll("blockquote [data-at]")]
  const problem = document.querySelector(".problem")
  function update() {
    const playing = !audio.paused
    listen.setAttribute("aria-label", playing ? "Pause sample" : "Play sample")
    listen.classList.toggle("playing", playing)
    const duration = audio.duration || Number(seek.max)
    seek.value = audio.currentTime
    seek.setAttribute("aria-valuetext", `${format(audio.currentTime)} of ${format(duration)}`)
    clock.textContent = `${format(audio.currentTime)} / ${format(duration)}`
    const current = phrases.findLast(phrase => audio.currentTime >= Number(phrase.dataset.at))
    phrases.forEach(phrase => phrase.classList.toggle("speaking", playing && current === phrase))
    const end = bars.length * audio.currentTime / duration
    bars.forEach((bar, i) => bar.classList.toggle("played", i < end))
  }
  bindTransport(audio, listen, seek, problem, update)
  const launch = document.querySelector('a[href="#demo"]')
  launch.onclick = event => {
    if (!event.ctrlKey && !event.metaKey && !event.shiftKey && !event.altKey && audio.paused) listen.click()
  }

  audio.hidden = true
  transport.hidden = false
  update()

  const modes = document.querySelector(".modes")
  const reset = enableCopy(document.querySelector("#demo .copy"), () => {
    const mode = modes.querySelector("input:checked").value
    return mode === "audio" ? null : modes.querySelector(`[data-mode="${mode}"]`)
  })

  // Keep the native radio group when scripts are off. Upgrade the same
  // choices to the kit's keyboard-operated segment and spring follower.
  const inputs = [...modes.querySelectorAll("input")]
  const tabs = document.createElement("div")
  tabs.className = "mb-segment"
  tabs.setAttribute("role", "tablist")
  tabs.setAttribute("aria-label", "What to paste")
  const swap = createSwapper(modes.querySelector(".result"))
  for (const input of inputs) {
    const label = input.closest("label")
    const button = document.createElement("button")
    button.textContent = label.textContent
    button.value = input.value
    button.id = "tab-" + input.value
    button.setAttribute("role", "tab")
    button.setAttribute("aria-selected", input.checked)
    button.tabIndex = input.checked ? 0 : -1
    const panel = modes.querySelector(`[data-mode="${input.value}"]`)
    panel.id = "example-" + input.value
    panel.setAttribute("role", "tabpanel")
    panel.setAttribute("aria-labelledby", button.id)
    button.setAttribute("aria-controls", panel.id)
    tabs.append(button)
    label.hidden = true
  }
  modes.querySelector(".result").before(tabs)
  mountSegment(tabs, {
    manageSelection: true,
    onSelect(index) {
      const previous = inputs.findIndex(input => input.checked)
      if (previous === index) return
      inputs[index].checked = true
      reset()
      swap.play({ direction: Math.sign(index - previous) })
    },
  })
}

// Keep the choices as real links. Without scripts, all sections are readable.
// With scripts, switching in place keeps the next choice within reach.
function compare(options) {
  const links = [...options.querySelectorAll("a")]
  const panels = links.map(link => document.getElementById(link.hash.slice(1)))
  const swap = createSwapper(document.querySelector(".alternatives"))
  function select() {
    const index = links.findIndex(link => link.hash === location.hash)
    if (location.hash && index < 0 && options.querySelector("[aria-current]")) return
    const selected = Math.max(0, index)
    const previous = links.findIndex(link => link.hasAttribute("aria-current"))
    if (previous >= 0 && previous !== selected) swap.play({ direction: Math.sign(selected - previous) })
    links.forEach((link, i) => {
      if (i === selected) link.setAttribute("aria-current", "true")
      else link.removeAttribute("aria-current")
      panels[i].hidden = i !== selected
    })
  }
  for (const link of links) {
    link.addEventListener("click", event => {
      if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey || location.protocol === "file:") return
      event.preventDefault()
      if (link.hash !== location.hash) history.pushState(null, "", link.hash)
      select()
    })
  }
  window.addEventListener("hashchange", select)
  select()
}

function openTarget() {
  const target = document.getElementById(location.hash.slice(1))
  if (target instanceof HTMLDetailsElement) target.open = true
}
openTarget()
window.addEventListener("hashchange", openTarget)

const options = document.querySelector(".options")
if (options) compare(options)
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
const print = document.querySelector(".print")
if (print) animate(print)
const guide = document.querySelector("#guide fieldset")
if (guide) {
  const preview = createSwapper(guide.querySelector("figure"))
  guide.onchange = () => preview.play()
}
