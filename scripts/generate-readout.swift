// Run from the project root. Rasterize only the HUD's fixed labels and
// tabular figures using the Inter variable font already bundled with Cantrip.
import AppKit

let path = "android/app/src/main/res/font/inter_variable.ttf"
let provider = CGDataProvider(url: URL(fileURLWithPath: path) as CFURL)!
let base = CTFontCreateWithGraphicsFont(CGFont(provider)!, 22, nil, nil)
let weightAxis = NSNumber(value: 0x77676874) // wght
let descriptor = CTFontDescriptorCreateCopyWithVariation(CTFontCopyFontDescriptor(base), weightAxis, 580)
let font = CTFontCreateWithFontDescriptor(descriptor, 22, nil)
let width = 1024, height = 32
let bitmap = CGContext(data: nil, width: width, height: height, bitsPerComponent: 8,
    bytesPerRow: width, space: CGColorSpaceCreateDeviceGray(), bitmapInfo: 0)!
bitmap.setFillColor(gray: 1, alpha: 1)
let labels = ["Transcribing", "Editing", "Done", "Error", "Audio", "Raw", "Clean", "Elevate", "Saving", "No audio"]
let digits = (0...9).map(String.init) + [":"]
var cursor = 0
let digitsStart = 828
var bytes = Data(count: width * height / 2)
for (i, title) in (labels + digits).enumerated() {
    let line = CTLineCreateWithAttributedString(NSAttributedString(string: title, attributes: [.font: font, .foregroundColor: NSColor.white]))
    let length = CTLineGetTypographicBounds(line, nil, nil, nil)
    let offset = i < labels.count ? cursor : digitsStart + (i - labels.count) * 16
    let span = i < labels.count ? Int(ceil(length)) + 10 : 16
    precondition(offset + span <= width)
    if i < labels.count {
        bytes[16 + 2*i] = UInt8(offset & 255)
        bytes[17 + 2*i] = UInt8(offset >> 8)
        cursor += span
        precondition(cursor <= digitsStart)
    }
    bitmap.textPosition = CGPoint(x: Double(offset) + ((Double(span) - length) / 2).rounded(), y: 9)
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
        let value = mask[idx] > 0 ? 8 + mask[idx] / 32 : UInt8((7 * shade / 255).rounded())
        bytes[idx / 2] |= value << (4 * (idx % 2))
    }
}
try bytes.write(to: URL(fileURLWithPath: "assets/icons/cantrip-readout.bin"))
