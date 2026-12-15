;(() => {
  const $ = (s) => document.querySelector(s)
  const work = $('#work')
  const paths = {
    link: 'M10 13a5 5 0 0 0 7.5.5l3-3a5 5 0 0 0-7-7l-1.8 1.8 M14 11a5 5 0 0 0-7.5-.5l-3 3a5 5 0 0 0 7 7l1.8-1.8',
    play: 'M6 4L20 12 6 20Z',
    pause: 'M8 4V20M16 4V20',
    theme: 'M21 12a9 9 0 1 1-18 0 9 9 0 0 1 18 0M12 3v18a9 9 0 0 0 0-18',
  }
  const icon = (id) =>
    '<svg aria-hidden="true" viewBox="0 0 24 24" fill="' +
    (['play', 'theme'].includes(id) ? 'currentColor' : 'none') +
    '" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"><path d="' +
    paths[id] +
    '"/></svg>'
  $('#theme').innerHTML = icon('theme')
  $('#link').innerHTML = icon('link')
  const titles = {
    studio: 'Voice in <em>motion.</em>',
    compare: 'Four <em>currents.</em>',
    components: 'The <em>controls.</em>',
    brand: 'The Cantrip <em>kit.</em>',
  }
  const directions = ['Dither', 'Engraving', 'Halftone', 'Stipple']
  const modes = ['Audio', 'Raw', 'Clean', 'Elevate']
  const phases = ['listening', 'silent', 'transcribing', 'editing', 'saving', 'backup', 'success', 'error']
  const labels = ['Listening', 'No audio', 'Transcribing', 'Editing', 'Saving', 'Backup', 'Done', 'Error']
  const notes = [
    'The simulated voice lifts the strands. At actual size, hover to bring the timer back.',
    'The strands settle when input goes quiet. The microphone can still be open.',
    'The voice runs inward as Cantrip transcribes. The count shows the current part.',
    'The strands fold back on themselves. The same line shows which part is being edited.',
    'A tighter ripple follows the recording as Cantrip writes the audio file.',
    'The primary editor hit its limit. A second editor is finishing the take. The details stay in History.',
    'The edit is ready. A backup can finish with the same gesture as the primary editor.',
    'The edit failed. The original transcript is safe. Open History to retry the edit.',
  ]
  const media = matchMedia('(prefers-reduced-motion: reduce)')
  const initial = {
    dir: 3,
    phase: 0,
    face: 2,
    mode: 3,
    light: 0,
    dark: 0,
    actual: 0,
    level: 100,
    reduce: +media.matches,
  }
  let state,
    view,
    playing = false,
    paused = false,
    playingStart = 0,
    phaseStart = 0,
    t = 0,
    last = 0,
    fadeFrom = null,
    fadeTime = 0
  let items = [],
    toastTimer
  window.studioDirection = () => state.dir
  const clock = (s) => [Math.floor(s / 60), s % 60].map((x) => String(x).padStart(2, '0')).join(':')
  window.caption = (phase, { mode, seconds, part, total }) => {
    const [name, details] = {
      listening: [mode, clock(seconds)],
      silent: ['No audio', clock(seconds)],
      transcribing: ['Transcribing', part + ' / ' + total],
      editing: ['Editing', part + ' / ' + total],
      saving: ['Saving', clock(seconds)],
      success: ['Done'],
      backup: ['Editing', clock(seconds)],
      error: ['Edit failed', 'Retry in History'],
    }[phase]
    return '<span class="caption">' + name + (details ? '<i></i><b>' + details + '</b>' : '') + '</span>'
  }
  const phaseNav = () =>
    '<div class="phase-nav" role="group" aria-label="State">' +
    labels.map((x, i) => '<button data-phase="' + i + '">' + x + '</button>').join('') +
    '</div>'
  const choices = (key, title, options) =>
    '<div role="group" aria-label="' +
    title +
    '" class="choices" data-key="' +
    key +
    '">' +
    options.map((x, i) => '<button data-' + key + '="' + i + '">' + x + '</button>').join('') +
    '</div>'
  const faces = choices('face', 'Caption style', ['Sans', 'Mono', 'Serif'])
  const canvas = (n = '', p = '') =>
    '<canvas aria-hidden="true" data-voice="' + n + '" data-fixed="' + p + '"></canvas>'
  const vis = (n = '') => '<div class="vis">' + canvas(n) + '<div class="readout"></div></div>'
  const ground = '<button data-action="ground"><i class="swatch"></i><span></span></button>'
  function studio() {
    return `<div class="workspace"><section>
      <div class="stage">
        <div class="row"><span id="current"></span>${ground}</div>
        ${vis()}
        <div class="row"><label>Signal <input type="range" min="0" max="100" value="${state.level}"></label>
        <button data-action="size">Actual size</button></div>
      </div>
      ${phaseNav()}<p class="note"></p></section>
      <aside>
        <div><h2>Print technique</h2><div class="directions">${directions
          .map(
            (x, i) =>
              `<button data-dir="${i}" class="micro">${canvas(i, 'listening')}<span class="row"><strong>${'ABCD'[i]}</strong>${x}</span></button>`,
          )
          .join('')}</div></div>
        <div class="group"><p>Caption</p>${faces}</div>
        <div class="group"><p>Output</p>${choices('mode', 'Output', modes)}</div>
      </aside></div>`
  }
  function compare() {
    return `<div class="row compare-head">${faces}${ground}</div>${phaseNav()}
      <div class="plates">${directions
        .map(
          (name, i) =>
            `<div class="plate"><div class="row"><span>${'ABCD'[i]} &nbsp; ${name}</span><button data-open="${i}">Explore ${'ABCD'[i]} ↗</button></div>${vis(i)}</div>`,
        )
        .join('')}</div>
      <p class="note"></p>
      <section class="atlas type-proof"><h2>One line, three voices</h2>
      <div class="samples">${['Sans', 'Mono', 'Serif'].map((face, i) => `<button data-face="${i}"><span>${face}</span><div class="readout"></div></button>`).join('')}</div></section>`
  }
  function atlas() {
    return `<section class="atlas"><div class="row"><h2></h2></div>
      <div class="samples">${phases
        .map(
          (phase, i) => `<button data-jump="${i}" aria-label="Inspect ${labels[i]}">${canvas('', phase)}
        ${window.caption(phase, { mode: modes[state.mode], seconds: i < 2 ? 81 : 8, part: 1, total: 2 })}</button>`,
        )
        .join('')}</div></section>`
  }
  function updateHash() {
    const params = new URLSearchParams()
    for (const key of Object.keys(initial)) if (state[key] !== initial[key]) params.set(key, state[key])
    const id = '#' + view + (params.size ? '?' + params : '')
    if (location.hash !== id) history.replaceState(null, '', id)
    for (const el of document.querySelectorAll('nav a')) {
      const page = el.hash.slice(1).split('?')[0]
      el.href = '#' + page + (params.size ? '?' + params : '')
      if (page === view) el.setAttribute('aria-current', 'page')
      else el.removeAttribute('aria-current')
    }
  }
  function load() {
    const [name, query] = location.hash.slice(1).split('?')
    view = Object.hasOwn(titles, name) ? name : 'studio'
    const q = new URLSearchParams(query)
    state = { ...initial }
    for (const key of Object.keys(state)) {
      const value = Number(q.get(key)),
        limit = { dir: 3, phase: 7, face: 2, mode: 3, level: 100 }[key] ?? 1
      if (q.has(key) && Number.isInteger(value) && value >= 0 && value <= limit) state[key] = value
    }
    playing = false
    paused = false
    phaseStart = t
    fadeFrom = null
    last = performance.now()
    $('h1').innerHTML = titles[view]
    const live = ['studio', 'compare'].includes(view)
    $('#controls').hidden = !live
    if (live) work.innerHTML = (view === 'studio' ? studio() : compare()) + atlas()
    else window.mountKit(work, view)
    items = Array.from(work.querySelectorAll('canvas[data-voice]'), (el) => ({
      el,
      ctx: el.getContext('2d', { willReadFrequently: true }),
    }))
    render()
    scrollTo(0, 0)
  }
  function updateCaption() {
    const phase = phases[state.phase],
      elapsed = Math.floor(t - phaseStart)
    const markup = window.caption(phase, {
      mode: modes[state.mode],
      seconds: (state.phase < 2 ? 81 : 5) + elapsed,
      part: Math.min(2, 1 + Math.floor(elapsed / 2)),
      total: 2,
    })
    for (const r of work.querySelectorAll('.readout')) {
      if (r.dataset.caption !== markup) {
        r.innerHTML = markup
        r.dataset.caption = markup
      }
      r.classList.toggle(
        'quiet',
        view === 'studio' && state.phase === 0 && state.actual === 1 && elapsed >= 2 && !state.reduce,
      )
    }
  }
  function render() {
    document.documentElement.dataset.mbTheme = document.body.dataset.theme = state.dark ? 'dark' : 'light'
    document.body.dataset.face = state.face
    work.dataset.ground = state.light ? 'light' : 'dark'
    $('#reduce').setAttribute('aria-pressed', String(!!state.reduce))
    $('#play').innerHTML =
      icon(playing ? 'pause' : 'play') + (playing ? 'Pause take' : paused ? 'Resume' : 'Play take')
    document.body.classList.toggle('still', !!state.reduce)
    updateHash()
    if (!items.length) return
    for (const key of ['dir', 'phase', 'face', 'mode']) {
      for (const el of work.querySelectorAll('button[data-' + key + ']'))
        el.setAttribute('aria-pressed', String(+el.dataset[key] === state[key]))
    }
    $('[data-action=ground] span').textContent = state.light ? 'Light ground' : 'Dark ground'
    if (view === 'studio') {
      $('#current').textContent = 'ABCD'[state.dir] + ' / ' + directions[state.dir]
      $('.vis').dataset.size = state.actual ? 'actual' : 'zoom'
      $('[data-action=size]').setAttribute('aria-pressed', String(!!state.actual))
      $('[data-action=size]').textContent = state.actual ? 'Enlarge' : 'Actual size'
      $('input[type=range]').disabled = state.phase !== 0
    }
    $('.atlas:not(.type-proof) h2').textContent = directions[state.dir] + ' in every state'
    $('.note').textContent =
      view === 'compare' && state.phase === 0
        ? 'Each print follows the same simulated voice. Open a study to change the input level.'
        : notes[state.phase]
    updateCaption()
    draw()
  }
  function draw() {
    const level = (state.level / 100) * (0.58 + 0.32 * Math.sin(t * 4.4) + 0.1 * Math.sin(t * 13))
    for (const { el, ctx } of items) {
      const fixed = el.dataset.fixed
      const proof = [state.dir, state.light, devicePixelRatio, innerWidth].join('/')
      if (fixed && el.dataset.proof === proof) continue
      const rect = el.getBoundingClientRect()
      if (!rect.width) continue
      const width = rect.width,
        height = rect.height,
        dpr = Math.min(3, devicePixelRatio)
      const w = Math.round(width * dpr),
        h = Math.round(height * dpr)
      if (el.width !== w || el.height !== h) {
        el.width = w
        el.height = h
      }
      ctx.setTransform(w / width, 0, 0, h / height, 0, 0)
      ctx.clearRect(0, 0, width, height)
      if (fixed) el.dataset.proof = proof
      const config = {
        width,
        height,
        time: t,
        direction: el.dataset.voice === '' ? state.dir : +el.dataset.voice,
        light: !!state.light,
        level: fixed ? 0.62 : level,
        reduced: !!state.reduce || !!fixed,
      }
      if (!fixed && !state.reduce && fadeFrom !== null && t - fadeTime < 0.22) {
        ctx.globalAlpha = 1 - (t - fadeTime) / 0.22
        drawVoice(ctx, { ...config, phase: phases[fadeFrom] })
        ctx.globalAlpha = 1 - ctx.globalAlpha
      }
      drawVoice(ctx, { ...config, phase: fixed || phases[state.phase] })
      ctx.globalAlpha = 1
    }
  }
  function setPhase(i) {
    if (i !== state.phase) {
      fadeFrom = state.phase
      fadeTime = t
    }
    state.phase = i
    phaseStart = t
  }
  function frame(now) {
    requestAnimationFrame(frame)
    if (now - last < 32 || !items.length) return
    if (!paused && !document.hidden) t += (now - last) / 1000
    last = now
    if (paused || document.hidden) return
    if (playing) {
      const seq = [
        [0, 4, 6],
        [0, 2, 6],
        [0, 2, 3, 6],
        [0, 2, 3, 6],
      ][state.mode]
      const index = Math.floor((t - playingStart) / 3)
      if (index >= seq.length) {
        playing = false
        render()
      } else if (state.phase !== seq[index]) {
        setPhase(seq[index])
        render()
      }
    }
    updateCaption()
    if (!state.reduce) draw()
  }
  work.addEventListener('input', (e) => {
    if (view === 'studio' && e.target.type === 'range') {
      state.level = +e.target.value
      updateHash()
      draw()
    }
  })
  work.addEventListener('click', (e) => {
    const button = e.target.closest('button')
    if (!button || !items.length) return
    const d = button.dataset
    if (d.open !== undefined || d.jump !== undefined) {
      if (d.open) state.dir = +d.open
      if (d.jump) setPhase(+d.jump)
      view = 'studio'
      updateHash()
      load()
      return
    }
    if (d.action === 'ground') state.light ^= 1
    if (d.action === 'size') {
      state.actual ^= 1
      phaseStart = t
    }
    if (d.phase) {
      paused = playing = false
      setPhase(+d.phase)
    }
    if (d.face !== undefined) state.face = +d.face
    if (d.dir !== undefined) {
      state.dir = +d.dir
      fadeFrom = null
    }
    if (d.mode) {
      state.mode = +d.mode
      paused = playing = false
      setPhase(0)
      $('.samples button .caption').outerHTML = window.caption('listening', {
        mode: modes[state.mode],
        seconds: 81,
      })
    }
    render()
  })
  $('#theme').onclick = () => {
    state.dark ^= 1
    render()
  }
  $('#reduce').onclick = () => {
    state.reduce ^= 1
    fadeFrom = null
    render()
  }
  $('#play').onclick = () => {
    if (playing) {
      paused = true
      playing = false
    } else {
      if (!paused) {
        playingStart = t
        setPhase(0)
      }
      paused = false
      playing = true
    }
    render()
  }
  $('#link').onclick = async () => {
    try {
      await navigator.clipboard.writeText(location.href)
      const toast = $('#toast')
      toast.textContent = 'View link copied'
      toast.hidden = false
      clearTimeout(toastTimer)
      toastTimer = setTimeout(() => (toast.hidden = true), 2000)
    } catch {
      prompt('Copy this view link', location.href)
    }
  }
  window.onhashchange = load
  window.onresize = () => draw()
  document.addEventListener('visibilitychange', () => {
    last = performance.now()
  })
  window.addEventListener(
    'scroll',
    () => {
      if (state.reduce) draw()
    },
    { passive: true },
  )
  media.addEventListener('change', () => {
    state.reduce = +media.matches
    render()
  })
  load()
  requestAnimationFrame(frame)
})()
