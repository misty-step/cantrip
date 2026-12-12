// A stationary print screen keeps the dots still while the voice moves.
// Node prints the first frame for links, reduced motion and script-free visits.
export const width = 960, height = 248
export const paper = [
  0xece7db, 0xdcd5c6, 0xb8b2a4, 0x6d675d, 0x1b1a16, 0xe4c5ab,
  0xd8936b, 0xc83819, 0xdf7545, 0xe24c26, 0xb83116, 0xd23f1e,
]
export const colors = [
  0x0e1115, 0x232832, 0x494961, 0x8990b5, 0xece8de, 0x772633,
  0xb63a31, 0xff572d, 0xe38941, 0xffb764, 0xfff3cb, 0xfffaf1,
]
const bayer = [0,8,2,10,12,4,14,6,3,11,1,9,15,7,13,5]
const inks = [[5,6,7,9,10], [1,2,3,4,4], [5,6,8,9,10]]
const { sin, cos, exp, abs, min, floor, round } = Math

export function printScreen() {
  let seed = 45
  const random = () => (seed = seed * 16807 % 2147483647) / 2147483647
  const plate = new Uint8Array(width * height)
  const gate = new Float32Array(plate.length)
  const pixels = new Uint8Array(plate.length)
  const sparks = []
  for (let i = 0; i < gate.length; i++) {
    const y = floor(i / width)
    gate[i] = (bayer[i % 4 + 4 * (y % 4)] + .5) / 16 + random() * .085
    if (random() < .012) plate[i] = random() > .86 ? 2 : 1
  }
  for (let i = 0; i < 85; i++) {
    const x = floor(random() * width)
    if (abs(x - width / 2) > 55) sparks.push([x, floor(18 + random() * (height - 36)), 1 + random() ** 4 * 5])
  }

  function spark(x, y, size, ink, curve) {
    for (let j = -size; j <= size; j++) {
      const span = floor((size - abs(j)) / (1 + curve * abs(j)))
      const offset = (y + j) * width
      pixels.fill(ink, offset + Math.max(0, x - span), offset + min(width, x + span + 1))
    }
  }

  // Tables keep the inner loop to one lookup per printed dot.
  const decay = Float32Array.from({length: 256}, (_, i) => exp(-i / 26))
  const pleats = Float32Array.from({length: 256}, (_, i) => {
    const t = i / 256
    return (.32 + .16 * cos(Math.PI * 7 * t)) * (1 - t)
  })
  const wave = [0,0,0]
  return function draw(time) {
    pixels.set(plate)
    for (let i = 0; i < width; i++) {
      const x = i / width * 2 - 1
      const f = 1 - exp(-6 * abs(x))
      const breath = sin(1.7 * time - 8 * abs(x)) * sin(time * .5)
      const amp = f * (77 + 7 * breath)
      wave[0] = sin(8*x + .1 + .55*sin(time)) * (.8 + .17*sin(12*x - time)) * amp
      wave[1] = cos(6*x - .65*sin(.74*time)) * .75 * amp
      wave[2] = -sin(12*x + .8*sin(.91*time)) * .56 * amp
      const scale = 26 / (5 + 10*f)
      for (let k = 2; k >= 0; k--) {
        const center = height / 2 + wave[k]
        const bend = (wave[(k+1)%3] - wave[k]) * .42
        const end = min(height, round(center + 78))
        for (let y = Math.max(0, round(center - 78)); y < end; y++) {
          const d = abs(y - center)
          const t = (y - center) / bend
          const band = t > 0 && t < 1 ? pleats[floor(t * 256)] : 0
          const energy = decay[min(255, floor(d*scale))] * .56 + band + .18 * decay[floor(d)]
          const pos = y * width + i
          if (energy > gate[pos]) pixels[pos] = inks[k][min(4, floor(energy * 3.8))]
        }
      }
    }
    for (let i = 0; i < sparks.length; i++) {
      const [x,y,r] = sparks[i]
      spark(x, y + round(3*sin(i+time)), round(r*(.82+.28*sin(i+time*1.6))), [4,7,9,10][i%4], 1)
    }
    const size = 45 + round(3 * sin(time*1.7))
    spark(width/2, height/2, size+4, 9, .14)
    spark(width/2, height/2, size, 10, .16)
    spark(width/2, height/2, size-8, 11, .16)
    return pixels
  }
}
