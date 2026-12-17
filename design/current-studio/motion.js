// Cantrip's four printing studies. All distances are in a 288 × 46 proof.
// Each frame is a function of time, so scrubbing never needs a warm-up.
;(() => {
  const { abs, sin, cos, PI, exp, sqrt, max, min, floor } = Math
  const clamp = (x) => max(0, min(x, 1))
  const envelope = (u) => clamp(1 - u * u)
  const dark = ['#F66642', '#FFBC62', '#8BAAFF', '#F3EFE5']
  const pale = ['#D23F1E', '#AC571C', '#405C9F', '#1B1A16']

  // Same stationary 8 × 8 screen as the Manaburn field and native Wisp.
  function screen(x, y) {
    const r = x ^ y
    return (
      (((r & 1) << 5) |
        ((y & 1) << 4) |
        ((r & 2) << 2) |
        ((y & 2) << 1) |
        ((r & 4) >> 1) |
        ((y & 4) >> 2)) /
        64 +
      1 / 128
    )
  }

  // One gesture per action, interpreted by each print. Recognition draws
  // ink inward, editing folds it back and saving winds it tighter.
  function trace(u, strand, { t, phase, voice }) {
    const spread = sin(1.4 * t + u * 7 + strand * 2.1)
    const a = envelope(u)
    const v = abs(u)
    switch (phase) {
      case 'transcribing':
        return (
          a *
          (2 * sin(u * 6 - t * 1.8) +
            min(1, 4.2 * v) * ((strand - 1) * 12 + 5 * sin(v * 13 + t * 2.7 + strand * 2)))
        )
      case 'editing':
        return (
          a *
          (11 * sin(u * 7.8 + t * 1.45 + strand * 2.1 + 1.5 * sin(u * 5 - t)) + 4 * cos(5 * u - t * 2.3))
        )
      case 'saving':
        return a * (7 * sin(u * 16 - t * 3 + strand * 1.7) + 1.8 * spread)
      case 'backup':
        return a * (13 * (strand - 1) * exp(-6 * u * u) + 4 * sin(9 * u + 1.7 * t + strand * 1.2))
      case 'success':
        return a * (1 + 4 * v) * spread
      case 'error':
        return a * (2 + 6 * exp(-45 * (v - 0.18) ** 2)) * spread
      default:
        return (
          a *
          (7 + 10 * voice) *
          (strand === 0
            ? sin(8.4 * u - 1.8 * t + 0.45 * sin(t + 7 * u))
            : strand === 1
              ? 0.85 * cos(6.2 * u + 1.4 * t)
              : 0.57 * spread)
        )
    }
  }

  function ink(s, strand, gleam) {
    if (s.phase === 'error') return s.colors[0]
    if (s.phase === 'success') return s.colors[gleam ? 3 : 1]
    if (gleam) return s.colors[s.light ? 3 : 1]
    if (s.phase === 'transcribing') return s.colors[[2, 3, 2][strand]]
    if (s.phase === 'saving') return s.colors[[1, 0, 1][strand]]
    if (s.phase === 'backup') return s.colors[[1, 2, 1][strand]]
    return s.colors[[0, 2, 1][strand]]
  }

  const pulse = (u, s) =>
    0.5 + 0.5 * cos(s.phase === 'transcribing' ? abs(u) * 13 + s.t * 4.3 : u * 11 - s.t * 3.2)

  // The screen stays registered to the desktop. Its density varies as the
  // strands cross. On the round screen the density governs the dot radius.
  function printScreen(c, s, round) {
    const pitch = round ? 2.85 : 1.48
    const columns = Math.floor(139 / pitch)
    const rows = Math.floor(22 / pitch)
    const dots = [[], [], [], []]
    for (let i = -columns; i <= columns; i++) {
      const x = i * pitch
      const u = x / 140
      const weight = envelope(u) * s.fade(x)
      const sweep = pulse(u, s)
      const width = (round ? 7.8 : 3.35) * (0.88 + sweep * 0.37) * (0.45 + weight * 0.55)
      const lines = [0, 1, 2].map((j) => {
        const y = trace(u, j, s)
        // A pair of displaced crests and a finer trough under the larger dots.
        return round ? y * 0.83 + weight * (j - 1) * 4 * sin(u * 5 - s.t) : y
      })
      for (let j = -rows; j <= rows; j++) {
        const y = j * pitch
        const first = abs(lines[0] - y),
          second = abs(lines[1] - y)
        const near = min(first, second, abs(lines[2] - y))
        const strand = near === first ? 0 : near === second ? 1 : 2
        const d = near / width
        if (d > 2.2) continue
        const amount =
          (1.14 * exp(-d * d * 2.3) + 0.19 * clamp(1 - d * 0.5)) *
          min(1, weight * 1.9) *
          (0.83 + sweep * 0.2) *
          clamp((23 - abs(y)) * 0.4)
        const mark = round
          ? clamp(amount + 0.09 - 0.23 * screen(i, j))
          : clamp((amount - screen(i, j)) * 4 + 0.5) * clamp(amount * 5)
        if (mark < 0.08) continue
        const bright = sweep > 0.78 && near < width * 0.24
        dots[bright ? 3 : strand].push(x, y, pitch * (0.12 + 0.34 * mark))
      }
    }
    dots.forEach((points, k) => {
      c.fillStyle = ink(s, k, k === 3)
      c.beginPath()
      for (let i = 0; i < points.length; i += 3) {
        const x = points[i],
          y = points[i + 1],
          r = points[i + 2]
        if (round) {
          c.moveTo(x + r, y)
          c.arc(x, y, r, 0, 2 * PI)
        } else c.fillRect(x - r, y - r, r * 2, r * 2)
      }
      if (round) c.fill()
    })
  }

  // Bundles of engraved lines turn back on themselves. Separate strands
  // share the same fold, but open into a fan as they round the corner.
  function engrave(c, s) {
    const opacity = c.globalAlpha
    const winding = s.phase === 'editing' ? 26 : 6
    for (const k of [1, 0, 2]) {
      const color = ink(s, k, false)
      const g = c.createLinearGradient(-136, 0, 136, 0)
      g.addColorStop(0, color + '00')
      g.addColorStop(0.22, color)
      if (s.complete) {
        g.addColorStop(0.43, color + '00')
        g.addColorStop(0.57, color + '00')
      }
      g.addColorStop(0.78, color)
      g.addColorStop(1, color + '00')
      c.strokeStyle = g
      for (let j = -2; j <= 2; j++) {
        c.globalAlpha = opacity * (j === 0 ? 1 : 0.77 - abs(j) * 0.15)
        c.lineWidth = j === 0 ? 1.12 : 0.61
        c.beginPath()
        for (let i = -120; i <= 120; i++) {
          const u = i / 120
          const a = envelope(u)
          const turn = s.phase === 'transcribing' ? 10 * abs(u) + s.t * 2.6 : 9 * u + s.t * 1.6
          const q = turn + k * 2.1 + 0.4 * sin(5 * u - s.t)
          const x = 137 * u + a * (winding + 1.6 * j) * cos(q)
          const y =
            0.67 * trace(u, k, s) + a * ((6 + j * 1.85) * sin(q) + 1.4 * cos(15 * u - 1.3 * s.t + k))
          c.lineTo(x, y)
        }
        c.stroke()
      }
    }
    c.globalAlpha = opacity
  }

  // Generated by scripts/stipple.py. Edit the shared signal there.
  const grains = Array.from({ length: 2110 }, (_, i) => {
    function hash(salt) {
      const state = (Math.imul(i * 6 + salt, 747796405) + 2891336453) >>> 0
      const word = Math.imul((state >>> ((state >>> 28) + 4)) ^ state, 277803737)
      return (((word >>> 22) ^ word) >>> 0) / 4294967296
    }
    return { start: hash(1), rate: hash(2), seed: hash(3), l1: hash(4), l2: hash(5), l3: hash(6) }
  })
  function listening(i, t, voice) {
    const strand = i % 3, k = strand
    const { start, rate, seed, l1, l2, l3 } = grains[i]
    const speed = 0.068 + rate * 0.067
    const lift = (l1 + l2 + l3 - 1.5) * 10.0
    const p = start + speed * t
    const x = 2.0 * (p - floor(p)) - 1.0
    const a = 1.0 - x * x
    const trace = [sin(8.4 * x - 1.8 * t + 0.45 * sin(t + 7.0 * x)), 0.85 * cos(6.2 * x + 1.4 * t), 0.57 * sin(1.4 * t + 7.0 * x + 2.1 * k)][strand]
    const path = (7.0 + 10.0 * voice) * trace
    const wake = sin(6.0 * x - 1.45 * t + k) * a
    const px = x * 137.0 + wake * (13.0 + lift)
    const py = a * (0.72 * path + wake * 4.2 + lift * (0.34 + 0.65 * abs(wake)))
    const pulse = cos(x * 11.0 - t * 3.2)
    const edge = min(1.0, (23.0 - abs(py)) * 0.33)
    const r = (0.28 + seed * seed * seed * 0.82) * min(1.0, a * 2.2) * edge * (0.95 + 0.39 * pulse)
    return [px, py, r]
  }
// End Stipple

  function stipple(c, s) {
    for (let k = 0; k < 3; k++) {
      c.fillStyle = ink(s, k, false)
      c.beginPath()
      for (let i = k; i < grains.length; i += 3) {
        if (s.phase === 'listening') {
          const [x, y, radius] = listening(i, s.t, s.voice)
          if (radius >= 0.16) {
            c.moveTo(x + radius, y)
            c.arc(x, y, radius, 0, 2 * PI)
          }
          continue
        }
        const { start, rate, seed, l1, l2, l3 } = grains[i]
        const speed = 0.068 + rate * 0.067
        const lift = (l1 + l2 + l3 - 1.5) * 10
        const r = 0.28 + seed ** 3 * 0.82
        const p = (start + speed * s.t) % 1
        const u = s.phase === 'transcribing' ? (i % 2 ? 1 : -1) * (1 - p) : 2 * p - 1
        const a = envelope(u)
        const wake = sin(6 * u - 1.45 * s.t + k) * a
        const x = u * 137 + wake * (13 + lift)
        const y = 0.72 * trace(u, k, s) + a * (wake * 4.2 + lift * (0.34 + 0.65 * abs(wake)))
        const radius =
          r *
          min(1, a * 2.2) *
          s.fade(x) *
          clamp((23 - abs(y)) * 0.33) *
          (0.56 + 0.78 * pulse(u, s)) *
          (s.phase === 'transcribing' ? min(1, abs(u) * 20) : 1)
        if (radius < 0.16) continue
        c.moveTo(x + radius, y)
        c.arc(x, y, radius, 0, 2 * PI)
      }
      c.fill()
    }
  }

  function seal(c, s) {
    c.lineWidth = 2.4
    c.lineCap = c.lineJoin = 'round'
    c.strokeStyle = s.colors[s.phase === 'error' ? 0 : 3]
    c.beginPath()
    if (s.phase === 'silent') {
      c.fillStyle = s.colors[1]
      for (let i = 7; i < 41; i++) {
        if (i % 4 === 0) continue
        for (const side of [-1, 1]) c.fillRect(side * i * 2.6 - 0.82, -0.82, 1.64, 1.64)
      }
      c.lineWidth = 1.7
      c.roundRect(-3.4, -10, 6.8, 13, 3.4)
      c.moveTo(-7, -1)
      c.arc(0, -1, 7, PI, 0, true)
      c.moveTo(0, 6)
      c.lineTo(0, 10)
      c.moveTo(-3, 10)
      c.lineTo(3, 10)
      c.stroke()
      c.strokeStyle = s.colors[0]
      c.beginPath()
      c.moveTo(-10, -10)
      c.lineTo(10, 10)
    } else if (s.phase === 'error') {
      c.moveTo(-6, -6)
      c.lineTo(6, 6)
      c.moveTo(-6, 6)
      c.lineTo(6, -6)
    } else {
      c.moveTo(-8, 0)
      c.lineTo(-2.5, 5.5)
      c.lineTo(8.5, -6)
    }
    c.stroke()
  }

  window.drawVoice = (c, { width, height, time, phase, direction, light, level, reduced }) => {
    const complete = phase === 'success' || phase === 'error'
    const s = {
      complete,
      fade: (x) => (complete ? clamp((abs(x) - 18) / 40) : 1),
      t: reduced ? 1.15 : time,
      phase,
      light,
      colors: light ? pale : dark,
      voice: reduced ? 0.7 : sqrt(clamp(level ?? 0.45)),
    }
    c.save()
    c.translate(width / 2, height / 2)
    c.scale(width / 288, height / 46)
    if (phase !== 'silent') {
      c.save()
      if (complete) {
        c.beginPath()
        c.rect(-144, -23, 128, 46)
        c.rect(16, -23, 128, 46)
        c.clip()
        c.scale(0.87, 0.72)
      }
      if (direction === 1) engrave(c, s)
      else if (direction === 3) stipple(c, s)
      else printScreen(c, s, direction === 2)
      c.restore()
    }
    if (complete || phase === 'silent') seal(c, s)
    c.restore()
  }
})()
