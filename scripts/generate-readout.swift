// Run from the project root. Rasterize only the HUD's fixed labels and
// tabular figures. Match the Serif option in Current studio at 2×.
import AppKit

func face(_ name: String, size: CGFloat) -> CTFont {
    let path = "assets/fonts/\(name).ttf"
    let provider = CGDataProvider(url: URL(fileURLWithPath: path) as CFURL)!
    return CTFontCreateWithGraphicsFont(CGFont(provider)!, size, nil, nil)
}
let labelFont = face("instrument-serif-latin-400-italic", size: 28)
let figureFont = face("ibm-plex-mono-latin-400-normal", size: 22)
let width = 1024, height = 32
let bitmap = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
    bytesPerRow: width, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0)!
bitmap.setFillColor(gray: 1, alpha: 1)
let labels = ["Transcribing", "Editing", "Done", "Error", "Audio", "Raw", "Clean", "Elevate", "Saving", "No audio"]
let digits = (0...9).map(String.init) + [":", "–", "/"]
var cursor = 0
let cell = 14
let digitsStart = width - digits.count * cell
var bytes = Data(count: width * height / 2)
for (i, title) in (labels + digits).enumerated() {
    let font = i < labels.count ? labelFont : figureFont
    let line = CTLineCreateWithAttributedString(NSAttributedString(string: title, attributes: [.font: font, .foregroundColor: NSColor.white]))
    let length = CTLineGetTypographicBounds(line, nil, nil, nil)
    let offset = i < labels.count ? cursor : digitsStart + (i - labels.count) * cell
    let span = i < labels.count ? Int(ceil(length)) + 12 : cell
    precondition(offset + span <= width)
    if i < labels.count {
        bytes[16 + 2*i] = UInt8(offset & 255)
        bytes[17 + 2*i] = UInt8(offset >> 8)
        cursor += span
        precondition(cursor <= digitsStart)
    }
    bitmap.textPosition = CGPoint(x: Double(offset) + ((Double(span) - length) / 2).rounded(), y: i < labels.count ? 8 : 10)
    CTLineDraw(line, bitmap)
    if i < labels.count { bytes[i] = UInt8(span) }
}
// Four bits per pixel keep this within the minimum 16 KiB uniform limit.
// Values below eight are the soft dark outline, the rest are face coverage.
let mask = bitmap.data!.assumingMemoryBound(to: UInt8.self)
for y in 1..<height {
    for x in 0..<width {
        let idx = y * width + x
        var shade = 0.0
        for dy in -4...4 where (0..<height).contains(y + dy) {
            for dx in -4...4 where (0..<width).contains(x + dx) {
                let proximity = min(1, max(0, (4.5 - hypot(Double(dx), Double(dy))) / 2.4))
                shade = max(shade, proximity * Double(mask[idx + dy * width + dx]))
            }
        }
        let fringe = min(1, Double(min(y, height - y)) / 3)
        let value = mask[idx] > 0 ? 8 + mask[idx] / 32 : UInt8((7 * fringe * shade / 255).rounded())
        bytes[idx / 2] |= value << (4 * (idx % 2))
    }
}
try bytes.write(to: URL(fileURLWithPath: "assets/icons/cantrip-readout.bin"))
