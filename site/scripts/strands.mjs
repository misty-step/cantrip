import { writeFileSync } from "node:fs"
import { deflateSync, crc32 } from "node:zlib"
import { printScreen, colors, paper, width, height } from "../cantrip/strands.mjs"

const dots = printScreen()(0)
const pixels = Buffer.alloc(height * (width + 1))
for (let row = 0; row < height; row++) {
  pixels.set(dots.subarray(row * width, (row + 1) * width), row * (width + 1) + 1)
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
for (const [name, inks] of [["horizon", colors], ["paper", paper]]) {
  const palette = Buffer.from(inks.flatMap(rgb => [rgb >> 16, rgb >> 8 & 255, rgb & 255]))
  writeFileSync(new URL(`../cantrip/${name}.png`, import.meta.url), Buffer.concat([
    Buffer.from("89504e470d0a1a0a", "hex"),
    chunk("IHDR", Buffer.concat([word(width), word(height), Buffer.from([8, 3, 0, 0, 0])])),
    chunk("PLTE", palette),
    chunk("IDAT", deflateSync(pixels, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]))
}
