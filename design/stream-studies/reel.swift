// From the repository root with Swift and ffmpeg on PATH:
// swift design/stream-studies/reel.swift streams.mp4 comparison.mp4
// The input is one 60 fps, 640 × 432 movie. The three streams stay at native size.
import CoreGraphics
import CoreText
import Foundation
import ImageIO

guard CommandLine.arguments.count == 3 else {
    fputs("Usage: swift design/stream-studies/reel.swift streams.mp4 comparison.mp4\n", stderr)
    exit(2)
}
let source = URL(fileURLWithPath: CommandLine.arguments[1]).standardizedFileURL
let output = URL(fileURLWithPath: CommandLine.arguments[2]).standardizedFileURL
precondition(source != output && FileManager.default.isReadableFile(atPath: source.path))

// Use frames to keep each change on the same sample as streams::timeline.
let chapters = [
    (0, "Audio", "Listening"), (180, "Raw", "Listening"),
    (360, "Clean", "Listening"), (540, "Elevate", "Listening"),
    (720, "Elevate", "Transcribing"), (960, "Elevate", "Editing"),
    (1200, "Elevate", "Delivered"), (1260, "Audio", "Listening"),
    (1380, "Audio", "Saving WAV"), (1572, "Audio", "Delivered"),
]
let directory = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: false)
defer { try? FileManager.default.removeItem(at: directory) }

func face(_ name: String, _ size: CGFloat) -> CTFont {
    let url = URL(fileURLWithPath: "assets/fonts/\(name).ttf")
    let font = CGFont(CGDataProvider(url: url as CFURL)!)!
    return CTFontCreateWithGraphicsFont(font, size, nil, nil)
}

let mark = CGImage(pngDataProviderSource: CGDataProvider(url:
    URL(fileURLWithPath: "assets/icons/cantrip-currents.png") as CFURL)!,
    decode: nil, shouldInterpolate: true, intent: .defaultIntent)!
let brand = face("instrument-serif-latin-400-normal", 38)
let label = face("instrument-serif-latin-400-italic", 48)
let stage = face("instrument-serif-latin-400-italic", 34)
let mode = face("ibm-plex-sans-latin-500-normal", 20)
let paper = CGColor(red: 0.926, green: 0.91, blue: 0.87, alpha: 1)
let ash = CGColor(red: 0.71, green: 0.73, blue: 0.77, alpha: 1)
let fire = CGColor(red: 0.91, green: 0.36, blue: 0.23, alpha: 1)

func plate(_ selection: String, _ phase: String, at path: URL) {
    let cg = CGContext(data: nil, width: 800, height: 584, bitsPerComponent: 8,
                       bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!,
                       bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    cg.interpolationQuality = .high
    @discardableResult
    func type(_ text: String, _ font: CTFont, _ ink: CGColor, x: CGFloat, y: CGFloat,
              align: CGFloat = 0) -> CGFloat {
        let attrs: [NSAttributedString.Key: Any] = [
            .init(kCTFontAttributeName as String): font,
            .init(kCTForegroundColorAttributeName as String): ink,
        ]
        let line = CTLineCreateWithAttributedString(NSAttributedString(string: text, attributes: attrs))
        let bounds = CTLineGetBoundsWithOptions(line, .useGlyphPathBounds)
        let left = x - align * bounds.width
        cg.textPosition = CGPoint(x: left - bounds.minX, y: 584 - y - bounds.midY)
        CTLineDraw(line, cg)
        return left
    }
    cg.draw(mark, in: CGRect(x: 43, y: 511, width: 36, height: 36))
    type("Cantrip", brand, paper, x: 89, y: 57)
    let left = type(phase, stage, paper, x: 756, y: 56, align: 1)
    let divider = type("/", stage, fire, x: left - 14, y: 55, align: 1)
    type(selection, mode, ash, x: divider - 14, y: 55, align: 1)
    cg.setFillColor(paper.copy(alpha: 0.21)!)
    cg.fill(CGRect(x: 44, y: 480, width: 712, height: 1))
    for (row, letter) in ["A", "B", "C"].enumerated() {
        type(letter, label, ash, x: 61, y: CGFloat(188 + 144 * row), align: 0.5)
    }
    let png = CGImageDestinationCreateWithURL(path as CFURL, "public.png" as CFString, 1, nil)!
    CGImageDestinationAddImage(png, cg.makeImage()!, nil)
    precondition(CGImageDestinationFinalize(png))
}

var sequence = "ffconcat version 1.0\n"
for (i, chapter) in chapters.enumerated() {
    let (first, selection, phase) = chapter
    let next = i + 1 < chapters.count ? chapters[i + 1].0 : 1620
    plate(selection, phase, at: directory.appendingPathComponent("\(i).png"))
    sequence += "file \(i).png\noption framerate 60\nduration \(Double(next - first) / 60)\n"
}
let list = directory.appendingPathComponent("headers.ffconcat")
try sequence.write(to: list, atomically: true, encoding: .utf8)

// Extend the actual decoded edge texels. A second RGB → YUV conversion of
// the background could otherwise leave a seam around the original image.
let render = Process()
render.executableURL = URL(fileURLWithPath: "/usr/bin/env")
render.arguments = [
    "ffmpeg", "-v", "error", "-nostdin", "-y", "-i", source.path,
    "-f", "concat", "-safe", "0", "-i", list.path,
    "-filter_complex", "[0:v]pad=800:584:116:116,fillborders=116:44:116:36[stage];[stage][1:v]overlay[v]",
    "-map", "[v]", "-an", "-map_metadata", "-1", "-c:v", "libx264", "-crf", "12",
    "-pix_fmt", "yuv420p", "-movflags", "+faststart", output.path,
]
try render.run()
render.waitUntilExit()
guard render.terminationStatus == 0 else { throw CocoaError(.fileWriteUnknown) }
