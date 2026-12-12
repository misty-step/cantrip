import { printScreen, colors, width, height } from "./strands.mjs"

function animate(canvas, button) {
  const context = canvas.getContext("2d", { alpha: false })
  if (!context) return
  const reduced = matchMedia("(prefers-reduced-motion: reduce)")
  const draw = printScreen()
  const palette = new Uint32Array(Uint8Array.from(colors.flatMap(rgb =>
    [rgb >> 16, rgb >> 8, rgb, 255])).buffer)
  const frame = context.createImageData(width, height)
  const pixels = new Uint32Array(frame.data.buffer)
  let paused = reduced.matches, visible = false, elapsed = 0, last = 0, request

  function paint(now) {
    if (now - last >= 1000 / 24) {
      elapsed += Math.min(80, now - last)
      last = now
      const dots = draw(elapsed / 1000)
      for (let i = 0; i < pixels.length; i++) pixels[i] = palette[dots[i]]
      context.putImageData(frame, 0, 0)
      canvas.hidden = false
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
  const chapters = document.querySelector(".chapters")
  const moments = [...document.querySelectorAll("[data-time]")]
  // Some static hosts serve the entire movie even for range requests.
  // Give those browsers a seekable source on the first chapter jump.
  let movie
  let selection = 0
  async function play(time) {
    const id = ++selection
    error.hidden = true
    if (video.error) video.load()
    try {
      if (time && !video.src.startsWith("blob:") &&
          (!video.seekable.length || video.seekable.end(0) < time)) {
        movie ??= fetch(video.src).then(response => {
          if (!response.ok) throw Error("Movie unavailable")
          return response.blob()
        })
        const blob = await movie
        if (id !== selection) return
        video.src = URL.createObjectURL(blob)
      }
      video.currentTime = time
      await video.play()
    } catch (e) {
      if (id !== selection || e.name === "AbortError") return
      movie = undefined
      error.hidden = false
    }
  }
  video.onerror = () => { error.hidden = false }
  video.onplaying = () => { error.hidden = true }
  document.querySelector(".retry").onclick = () => play(0)
  if (!chapters) return
  chapters.hidden = false
  document.querySelector('[href="#demo"]').onclick = () => play(0)
  for (const button of moments) button.onclick = () => play(Number(button.dataset.time))
  video.ontimeupdate = () => {
    const active = moments.findLast(button => video.currentTime >= Number(button.dataset.time))
    for (const button of moments) {
      if (button === active && !video.ended) button.setAttribute("aria-current", "step")
      else button.removeAttribute("aria-current")
    }
  }
}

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
