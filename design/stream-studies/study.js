const $ = selector => document.querySelector(selector)
const movie = $('#movie')
const stage = $('#stage')
const seek = $('#seek')
const reduce = matchMedia('(prefers-reduced-motion: reduce)')
const chapters = [
  [0, 'Audio', 'Listening', 'Audio'],
  [3, 'Raw', 'Listening', 'Raw'],
  [6, 'Clean', 'Listening', 'Clean'],
  [9, 'Elevate', 'Listening', 'Elevate'],
  [12, 'Transcribe', 'Transcribing', 'Elevate'],
  [16, 'Edit', 'Editing', 'Elevate'],
  [20, 'Deliver', 'Delivered', 'Elevate'],
  [21, 'Save WAV', 'Listening', 'Audio'],
]
const controls = [...document.querySelectorAll('[data-view]:is(button)')]
const bands = [...document.querySelectorAll('[data-row]')]
let repeat = null
let current = -1
let initial = true
let running = false

// One native movie keeps every row on the same frame, including during seeks.
function show(view) {
  if (!['all', 'a', 'b', 'c'].includes(view)) view = 'all'
  stage.dataset.view = view
  controls.forEach(b => b.setAttribute('aria-pressed', b.dataset.view === view))
  for (const b of bands) {
    b.hidden = view !== 'all' && view !== b.dataset.row
    b.setAttribute('aria-label', view === 'all' ? 'View ' + b.dataset.row.toUpperCase() + ' alone' : 'Compare all three')
  }
  stage.classList.remove('changed')
  requestAnimationFrame(() => stage.classList.add('changed'))
  if (location.hash.slice(1) !== view) history.replaceState(null, '', '#' + view)
}
controls.forEach(b => b.onclick = () => show(b.dataset.view))
bands.forEach(b => b.onclick = () => show(stage.dataset.view === 'all' ? b.dataset.row : 'all'))
show(location.hash.slice(1))
window.onhashchange = () => show(location.hash.slice(1))

function toggle(id, action) {
  const b = $(id)
  b.onclick = () => {
    const pressed = b.getAttribute('aria-pressed') !== 'true'
    b.setAttribute('aria-pressed', pressed)
    action(pressed)
  }
}
toggle('#actual', on => stage.classList.toggle('actual', on))
toggle('#speed', on => movie.playbackRate = on ? 0.5 : 1)
toggle('#repeat', on => {
  movie.loop = !on
  repeat = on ? Math.max(current, 0) : null
})

function jump(time) {
  const t = Math.max(0, Math.min(Number(seek.max), time))
  if (repeat !== null) repeat = chapter(t)
  movie.currentTime = t
  draw(t)
}

const keys = chapters.map(([start, label], i) => {
  const button = document.createElement('button')
  button.textContent = label
  button.onclick = () => {
    // A paused preview should land on a recognizable still, clear of the fade.
    const offset = movie.paused ? [0.73, 0.73, 0.73, 0.73, 2.28, 1.8, 0.125, 4.24][i] : (start === 21 ? 2 : 0)
    jump(start + offset)
  }
  $('.chapters').appendChild(button)
  return button
})

function chapter(t) {
  return chapters.findLastIndex(([start]) => t >= start)
}

function draw(t) {
  const i = chapter(t)
  if (i < 0) return
  const [, , phase, mode] = chapters[i]
  const name = t >= 26.2 ? 'Delivered' : t >= 23 ? 'Saving' : phase
  if (i !== current || name !== $('#phase').textContent) {
    current = i
    keys.forEach((b, j) => b.setAttribute('aria-current', i === j))
    $('#phase').textContent = name
    $('#mode').textContent = mode
  }
  seek.value = t
  seek.style.setProperty('--played', (t / 27 * 100) + '%')
  const stamp = '00:' + String(Math.floor(t)).padStart(2, '0')
  const display = stamp + ' / 00:27'
  if ($('time').textContent !== display) $('time').textContent = display
  const label = stamp + ', ' + name + ', ' + mode
  if (seek.getAttribute('aria-valuetext') !== label) seek.setAttribute('aria-valuetext', label)
}

function frame() {
  running = !movie.paused
  if (!movie.seeking && repeat !== null && movie.currentTime >= (chapters[repeat + 1]?.[0] ?? 26.96)) {
    movie.currentTime = chapters[repeat][0]
  }
  draw(movie.currentTime)
  if (running) requestAnimationFrame(frame)
}
async function play() {
  try { await movie.play() } catch (e) {
    if (e.name !== 'NotAllowedError' && e.name !== 'AbortError') reportError()
  }
}
function syncPlay() {
  $('#play').setAttribute('aria-label', movie.paused ? 'Play' : 'Pause')
  if (!running) frame()
}
movie.onpause = movie.onplay = syncPlay
movie.onseeked = () => draw(movie.currentTime)
movie.onended = () => {
  movie.currentTime = chapters[repeat ?? 0][0]
  play()
}
function reportError() {
  $('#status').hidden = false
  $('#status').textContent = 'The preview could not play. Open the comparison MP4 in a video player.'
  $('#bands').hidden = true
}
movie.onerror = reportError
function ready() {
  if (!initial) return
  initial = false
  $('#status').hidden = true
  // Match the matte after the browser's video color conversion.
  try {
    const ctx = document.createElement('canvas').getContext('2d')
    ctx.drawImage(movie, 0, 0, 1, 1, 0, 0, 1, 1)
    const pixel = ctx.getImageData(0, 0, 1, 1).data
    document.body.style.setProperty('--back', 'rgb(' + pixel.slice(0,3).join(',') + ')')
  } catch { /* The local file preview may disallow sampling. */ }
  jump(0.72)
  if (!reduce.matches) play()
}
movie.onloadeddata = ready
if (movie.error) reportError()
else if (movie.readyState >= 2) ready()
reduce.onchange = () => { if (reduce.matches) movie.pause() }
$('#play').onclick = () => movie.paused ? play() : movie.pause()
seek.oninput = () => jump(Number(seek.value))
document.addEventListener('keydown', e => {
  if (e.metaKey || e.ctrlKey || e.altKey) return
  const key = e.key.toLowerCase()
  if (['a','b','c'].includes(key)) show(key)
  else if (key === 'escape') show('all')
  else if (key === ' ' && e.target.tagName !== 'BUTTON') $('#play').click()
  else if (key === 'arrowleft' || key === 'arrowright') {
    movie.pause()
    jump(movie.currentTime + (key === 'arrowleft' ? -1 : 1) / 60)
  } else return
  e.preventDefault()
})
