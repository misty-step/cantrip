// The studio's Stipple listening signal. The same indexed frame draws the
// live canvas, social and README images, footer and script-free fallback.
export const width = 960, height = 248
const { sin, cos, sqrt, abs, min, max, floor } = Math

// Sixteen coverage steps per ink keep the dots round at small sizes.
function palette(ground, inks) {
  return [ground, ...inks.flatMap(ink => Array.from({ length: 16 }, (_, i) => {
    const mix = shift => {
      const a = (ground >> shift) & 255, b = (ink >> shift) & 255
      return Math.round(a + (b - a) * (i + 1) / 16)
    }
    return (mix(16) << 16) | (mix(8) << 8) | mix(0)
  }))]
}
export const paper = palette(0xece7db, [0xd23f1e, 0x405c9f, 0xac571c])
export const colors = palette(0x0e1115, [0xf66642, 0x8baaff, 0xffbc62])

export function printScreen() {
  const pixels = new Uint8Array(width * height)
  // Use the same integer seeds as grain_seed in src/rune_hud/wisp.wgsl.
  const grains = Array.from({ length: 2110 }, (_, i) => {
    function hash(salt) {
      const state = (Math.imul(i * 6 + salt, 747796405) + 2891336453) >>> 0
      const word = Math.imul((state >>> ((state >>> 28) + 4)) ^ state, 277803737)
      return (((word >>> 22) ^ word) >>> 0) / 4294967296
    }
    return {
      start: hash(1),
      speed: .068 + hash(2) * .067,
      radius: .28 + hash(3) ** 3 * .82,
      lift: (hash(4) + hash(5) + hash(6) - 1.5) * 10,
    }
  })

  function dot(x, y, radius, ink) {
    const edge = radius + .5
    for (let j = max(0, floor(y - edge)); j <= min(height - 1, y + edge); j++) {
      const dy = j - y
      for (let i = max(0, floor(x - edge)); i <= min(width - 1, x + edge); i++) {
        const dx = i - x
        const coverage = min(16, Math.round(16 * (edge - sqrt(dx * dx + dy * dy))))
        const index = j * width + i
        if (coverage > 0 && (!pixels[index] || coverage > (pixels[index] - 1) % 16)) {
          pixels[index] = ink * 16 + coverage
        }
      }
    }
  }

  return function draw(time, pressure = 0, level) {
    const t = 1.15 + time * .72
    const voice = sqrt(level ?? (.49 + .32 * sin(time * 4.4) + .1 * sin(time * 13)))
    pixels.fill(0)
    for (let i = 0; i < grains.length; i++) {
      const k = i % 3
      const { start, speed, radius, lift } = grains[i]
      const u = 2 * ((start + speed * t) % 1) - 1
      const a = 1 - u * u
      const trace = k === 0 ? sin(8.4 * u - 1.8 * t + .45 * sin(t + 7 * u))
        : k === 1 ? .85 * cos(6.2 * u + 1.4 * t) : .57 * sin(1.4 * t + u * 7 + k * 2.1)
      const wake = sin(6 * u - 1.45 * t + k) * a
      const x = u * 137 + wake * (13 + lift)
      const y = a * (.72 * (7 + 10 * voice) * trace + wake * 4.2 + lift * (.34 + .65 * abs(wake)))
      const pulse = .95 + .39 * cos(u * 11 - t * 3.2)
      const r = radius * min(1, a * 2.2) * min(1, (23 - abs(y)) * .33) * pulse
      if (r >= .16) dot(width * (.5 + x / 288), height * (.5 + y / 46), r * (3.8 + pressure), k)
    }
    return pixels
  }
}
