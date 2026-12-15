// One voice in two inks. The mask stays registered while the filaments move.
// Node uses the same first frame for social links and script-free browsers.
export const width = 960, height = 248
export const paper = [
  0xece7db, 0xc8c0ac, 0x9d9989, 0x5e5a4f, 0x1b1a16,
  0xecc1a8, 0xe58b64, 0xd23f1e, 0xbb381b, 0x8c301c,
]
export const colors = [
  0x0e1115, 0x343b40, 0x717882, 0xc1c4bf, 0xece8de,
  0x5c2a25, 0xb03c26, 0xe85b3a, 0xff9860, 0xffdfae,
]
const bayer = [0,8,2,10,12,4,14,6,3,11,1,9,15,7,13,5]
const { sin, cos, exp, abs, min, max, floor } = Math

export function printScreen() {
  let seed = 45
  const random = () => (seed = seed * 16807 % 2147483647) / 2147483647
  const pixels = new Uint8Array(width * height)
  const threshold = Float32Array.from(pixels, (_, i) =>
    (bayer[i % 4 + 4 * (floor(i / width) % 4)] + .5) / 16 + random() * .125)
  const decay = Float32Array.from({length: 512}, (_, i) => exp(-i / 16))

  // A narrow spine trails off into irregularly spaced hairlines. Work only
  // on the strip of the plate each strand crosses, at most two inks per dot.
  function brush(x, y, breadth, weight, ink) {
    const radius = 5 * breadth
    const end = min(height, floor(y + radius))
    for (let j = max(0, floor(y - radius)); j < end; j++) {
      const offset = x + j * width
      const d = abs(j - y) / breadth
      const light = weight * (.82 * decay[floor(16*d)] + .48 * decay[min(511, floor(94*d))])
      if (light > threshold[offset]) pixels[offset] = ink + min(3, floor(light * 3.6))
    }
  }

  return function draw(time, amplitude = 0) {
    pixels.fill(0)
    for (let x = 0; x < width; x++) {
      const u = x / width
      const t = time * .44
      const phase = u * 12 + .54 * sin(t - u * 3)
      const scale = .88 + .12 * cos(4 * phase - t) + .13 * amplitude
      const low = 10 * sin(phase - .85 + .5 * sin(t))
      const swell = 80 * sin(phase - .28 + .33 * cos(t + 4*u)) * scale
      const undertow = -55 * cos(phase * .83 + 1.38 + .5 * sin(t * .8)) * scale
      const high = 28 * sin(phase * 1.74 - .25 - .54 * sin(t))
      for (const [a, b, ink, strength] of [
        [high + low, undertow, 5, .65],
        [undertow, swell, 1, .95],
        [swell, high - low, 5, 1.1],
      ]) {
        // Stagger the folds so the leading edges cross and separate.
        const pressure = .72 + .28 * sin(phase * 1.8 - t + ink)
        for (let k = 11; k >= 0; k--) {
          const f = k / 12
          const center = height / 2 + a + (b - a) * .68 * f + f * 6 * sin(phase * 2 + f * 4 - t)
          const width = k ? 1.35 + .26 * cos(k + phase) : 3 + 4 * pressure
          const weight = strength * (k ? (1-f) * (.8 + .3 * cos(k * 1.4)) : 1 + amplitude * .1)
          brush(x, center, width, weight, ink)
        }
      }
    }
    return pixels
  }
}
