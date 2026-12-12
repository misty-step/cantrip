// The public site's two-ink landscape. One pixel is one printed dot.
// Regenerate the shared README and site artwork with node site/scripts/horizon.mjs.
import { writeFileSync } from "node:fs"
import { deflateSync, crc32 } from "node:zlib"

const width = 1000, height = 400
const paper = 0, ink = 1, sun = 2
const pixels = Buffer.alloc(height * (width + 1))
const put = (x, y, color) => {
  if (x >= 0 && x < width && y >= 0 && y < height) pixels[y * (width + 1) + 1 + x] = color
}
const bayer = [
  [0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5],
]
const dot = (x, y, v) => bayer[y & 3][x & 3] + .5 < 16 * v
let seed = 43
const random = () => (seed = seed * 16807 % 2147483647) / 2147483647
const noise = Array.from({ length: 4096 }, () => random() - .5)
function slope(t) {
  const a = Math.floor(t), b = t - a
  return noise[a & 4095] * (1 - b) + noise[(a + 1) & 4095] * b
}
const rock = t => slope(t / 31) * 22 + slope(t / 11) * 10 + slope(t / 4) * 6 + slope(t) * 3

// Sun and dry brush marks across the water.
for (let y = 0; y < height; y++) {
  for (let x = 0; x < width; x++) {
    if (Math.hypot(x - 757, y - 126) < 84 && dot(x, y, 1.14 - Math.max(0, y - 120) / 110)) put(x, y, sun)
    if (y < 285) continue
    const ripple = slope(x / 8 + 37 * y) + slope(x / 24 - 7 * y)
    if (Math.abs(x - 757) < 30 + (y - 285) * .42 + ripple * 62 && ripple > -.09) put(x, y, sun)
    else if (ripple > .5 || dot(x, y, .04 + (y - 285) * .002)) put(x, y, ink)
  }
}

function ridge(points, density, roughness, offset, waterline, trees = 0) {
  let segment = 1
  for (let x = 0; x < width; x++) {
    while (x > points[segment][0]) segment++
    const [a, u] = points[segment - 1], [b, v] = points[segment]
    const top = Math.round(u + (x - a) * (v - u) / (b - a) + rock(x + offset) * roughness)
    const base = Math.floor(waterline + slope(x / 26) * 2)
    for (let y = top; y <= base; y++) {
      const depth = (y - top) / Math.max(1, base - top)
      const texture = rock(x + y * .54 + offset) / 90 * (1 - depth)
      put(x, y, dot(x, y, density - .16 * depth + texture) ? ink : paper)
    }
    if (trees && random() < .38) {
      const trunk = Math.round(trees * (.25 + random() * .75))
      for (let j = 0; j < trunk; j++) {
        const span = Math.floor(j * (.04 + random() * .16))
        for (let i = -span; i <= span; i++) put(i + x, top - trunk + j + 3, ink)
      }
    }
  }
}

ridge([[0,272],[230,290],[410,283],[542,200],[596,229],[676,150],[721,195],[818,126],[880,167],[1000,74]], .26, .84, 25, 286)
ridge([[0,280],[300,303],[460,254],[584,197],[650,228],[711,205],[782,236],[924,105],[1000,176]], .46, .95, 412, 285)
ridge([[0,274],[342,316],[468,274],[543,242],[617,263],[758,300],[900,215],[1000,158]], .65, .67, 493, 289)
ridge([[0,286],[225,322],[374,289],[444,260],[536,282],[590,270],[747,311],[866,294],[1000,223]], .89, .43, 81, 301, 11)
ridge([[0,268],[66,296],[205,337],[313,316],[400,302],[530,324],[651,337],[735,358],[862,332],[1000,305]], 1.11, .56, 131, 403, 16)
ridge([[0,319],[106,327],[277,365],[465,355],[638,380],[767,371],[918,352],[1000,317]], 1.25, .57, 318, 403, 35)

// Small flights in the open part of the sky.
for (const [x, y, span] of [[570, 124, 6], [592, 118, 8], [609, 100, 5], [555, 106, 4]]) {
  for (let i = -span; i <= span; i++) {
    const dy = Math.round(Math.sqrt(Math.abs(i)) * 1.5 - i * .12)
    put(x + i, y - dy, ink)
    if (Math.abs(i) < span * .55) put(x + i, y - dy + 1, ink)
  }
}

function word(n) {
  const buffer = Buffer.alloc(4)
  buffer.writeUInt32BE(n)
  return buffer
}
function chunk(name, bytes) {
  const body = Buffer.concat([Buffer.from(name), bytes])
  return Buffer.concat([word(bytes.length), body, word(crc32(body))])
}
writeFileSync(new URL("../cantrip/horizon.png", import.meta.url), Buffer.concat([
  Buffer.from("89504e470d0a1a0a", "hex"),
  chunk("IHDR", Buffer.concat([word(width), word(height), Buffer.from([8, 3, 0, 0, 0])])),
  chunk("PLTE", Buffer.from("f3efe40e1115da4826", "hex")),
  chunk("IDAT", deflateSync(pixels, { level: 9 })),
  chunk("IEND", Buffer.alloc(0)),
]))
