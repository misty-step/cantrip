import { createSwapper, mountSegment } from "./manaburn/motion.mjs"
import { mountRange } from "./manaburn/range.mjs"
import { createTheme, THEME_MODES as modes } from "./manaburn/theme.mjs"
import { sweep, colors, paper, width, height } from "./strands.mjs"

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
    // The initial picture follows the OS before the explicit preference loads.
    img.closest("picture")?.querySelector("source")?.remove()
  }
  switcher.hidden = false
}
theme.subscribe(updateTheme)
updateTheme()

// Draw the shared Stipple directly at display resolution. No per-pixel
// copies, second animation clock or graphics context behind the voice.
function animate(canvas) {
  // Prefer a CPU-backed surface. Chrome's software GPU stalls on thousands
  // of tiny fills per frame. Keep the dots in their original overlap order.
  const ctx = canvas.getContext("2d", { willReadFrequently: true })
  if (!ctx) return
  const print = canvas.parentElement
  const signature = print.closest(".signature")
  const reduced = matchMedia("(prefers-reduced-motion: reduce)")
  const peaks = [...document.querySelectorAll(".wave path")].map(bar => Number(bar.dataset.peak))
  const inks = palette => [16, 32, 48].map(i => "#" + palette[i].toString(16).padStart(6, "0"))
  const palettes = { light: inks(paper), dark: inks(colors) }
  let visible = false, elapsed = 0, last, request, pressure = 0
  let pointer = -width

  function render() {
    const palette = palettes[signature ? "dark" : theme.resolved]
    const bin = audio && !audio.paused ? Math.floor(peaks.length * audio.currentTime / audio.duration) : -1
    ctx.clearRect(0, 0, width, height)
    sweep(elapsed, 0, peaks[bin], (x, y, radius, ink) => {
      const wake = Math.max(0, 1 - Math.abs(pointer - x) / 140) * pressure
      ctx.fillStyle = palette[ink]
      ctx.beginPath()
      ctx.arc(x, y, radius * (1 + wake * .6), 0, 2 * Math.PI)
      ctx.fill()
    })
  }
  function resize() {
    // Match object-fit: cover on the still, including the phone crop.
    const ratio = Math.min(devicePixelRatio, 2)
    canvas.width = Math.round(print.clientWidth * ratio)
    canvas.height = Math.round(print.clientHeight * ratio)
    const scale = Math.max(canvas.width / width, canvas.height / height)
    ctx.setTransform(scale, 0, 0, scale, (canvas.width - scale * width) / 2, (canvas.height - scale * height) / 2)
    render()
  }
  function paint(now) {
    const dt = last == null ? 0 : Math.min(now - last, 50)
    last = now
    elapsed += dt / 1000
    pressure *= Math.exp(-dt / 220)
    render()
    request = requestAnimationFrame(paint)
  }
  function update() {
    cancelAnimationFrame(request)
    last = undefined
    if (reduced.matches) {
      pressure = elapsed = 0
      render()
    } else if (visible && !document.hidden) {
      request = requestAnimationFrame(paint)
    }
  }
  function touch(event) {
    if (reduced.matches) return
    const rect = canvas.getBoundingClientRect()
    const scale = Math.max(rect.width / width, rect.height / height)
    pointer = width / 2 + (event.clientX - rect.left - rect.width / 2) / scale
    pressure = 1
  }
  canvas.addEventListener("pointermove", touch)
  canvas.addEventListener("pointerdown", touch)
  if (!signature) theme.subscribe(render)
  reduced.addEventListener("change", update)
  document.addEventListener("visibilitychange", update)
  new ResizeObserver(resize).observe(print)
  new IntersectionObserver(([entry]) => {
    visible = entry.isIntersecting
    signature?.classList.toggle("in-view", visible)
    update()
  }).observe(print)
  resize()
  canvas.hidden = false
  print.querySelector("picture, img").hidden = true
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
    update(time)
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
  let attempt = 0
  function reset() {
    attempt++
    button.removeAttribute("aria-busy")
    delete button.dataset.feedback
    message.textContent = label
    button.hidden = !getSource()
  }
  button.onclick = async () => {
    const source = getSource()
    if (!source || button.hasAttribute("aria-busy")) return
    const current = ++attempt
    button.setAttribute("aria-busy", "true")
    message.textContent = "Copying…"
    try {
      await navigator.clipboard.writeText(source.textContent)
      if (current !== attempt) return
      message.textContent = "Copied"
      button.dataset.feedback = "copied"
    } catch {
      if (current !== attempt) return
      button.dataset.feedback = "manual"
      window.getSelection().selectAllChildren(source)
      message.textContent = "Text selected. Copy manually."
    } finally {
      if (current === attempt) button.removeAttribute("aria-busy")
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
  function update(position) {
    // The sample can be scrubbed before its first download finishes.
    const time = typeof position === "number" ? position : audio.currentTime
    const playing = !audio.paused
    listen.setAttribute("aria-label", playing ? "Pause sample" : "Play sample")
    listen.classList.toggle("playing", playing)
    const duration = audio.duration || Number(seek.max)
    seek.value = time
    seek.setAttribute("aria-valuetext", `${format(time)} of ${format(duration)}`)
    clock.textContent = `${format(time)} / ${format(duration)}`
    const current = phrases.findLast(phrase => time >= Number(phrase.dataset.at))
    phrases.forEach(phrase => phrase.classList.toggle("speaking", playing && current === phrase))
    const end = bars.length * time / duration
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
document.querySelectorAll(".voice").forEach(animate)
const guide = document.querySelector("#guide fieldset")
if (guide) {
  const preview = createSwapper(guide.querySelector("figure"))
  guide.onchange = () => preview.play()
}
