#!/usr/bin/env swift
// Generate desktop, iOS and web assets from the website's vector master with AppKit.
import AppKit
import zlib

let macOnly = CommandLine.arguments.contains("--mac-only")
let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
let assets = root.appendingPathComponent("assets/icons")
let source = root.appendingPathComponent("site/cantrip/mark.svg")
let fm = FileManager.default
let temp = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
let iconset = temp.appendingPathComponent("Cantrip.iconset")
try fm.createDirectory(at: iconset, withIntermediateDirectories: true)
defer { try? fm.removeItem(at: temp) }

func render(_ svg: Data, size: Int, inset: Int, opaque: Bool = false) throws -> Data {
    guard let image = NSImage(data: svg),
          let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
              bitsPerSample: 8, samplesPerPixel: opaque ? 3 : 4, hasAlpha: !opaque, isPlanar: false,
              colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 32),
          let context = NSGraphicsContext(bitmapImageRep: bitmap) else {
        throw CocoaError(.fileReadCorruptFile)
    }
    NSGraphicsContext.saveGraphicsState()
    defer { NSGraphicsContext.restoreGraphicsState() }
    NSGraphicsContext.current = context
    let side = size - 2 * inset
    image.draw(in: NSRect(x: inset, y: inset, width: side, height: side))
    guard let data = bitmap.representation(using: .png, properties: [:]) else {
        throw CocoaError(.fileWriteUnknown)
    }
    return data
}

let master = try Data(contentsOf: source)
for points in [16, 32, 128, 256, 512] {
    for scale in [1, 2] {
        let px = points * scale
        let name = "icon_\(points)x\(points)" + (scale == 2 ? "@2x" : "") + ".png"
        let data = try render(master, size: px, inset: Int((Double(px) * 0.085).rounded()))
        try data.write(to: iconset.appendingPathComponent(name))
    }
}
let command = Process()
command.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
command.arguments = ["-c", "icns", iconset.path, "-o", assets.appendingPathComponent("cantrip-app.icns").path]
try command.run()
command.waitUntilExit()
guard command.terminationStatus == 0 else { exit(1) }

// The three currents share one silhouette. On paper use Cantrip's deeper
// vermilion. System menu templates and trays use the foreground alpha only.
let document = try XMLDocument(data: master)
func part(_ id: String) throws -> XMLElement {
    guard let element = try document.nodes(forXPath: "//*[@id='\(id)']").first as? XMLElement
    else { throw CocoaError(.fileReadCorruptFile) }
    return element
}
guard let svg = document.rootElement(),
      let outline = try part("currents").attribute(forName: "d")?.stringValue
else { throw CocoaError(.fileReadCorruptFile) }
if !macOnly {
    // iOS applies its own corner mask and requires a fully opaque source image.
    let ios = root.appendingPathComponent("ios/Cantrip/App/Assets.xcassets/AppIcon.appiconset")
    try fm.createDirectory(at: ios, withIntermediateDirectories: true)
    try part("tile").attribute(forName: "rx")?.stringValue = "0"
    try render(document.xmlData, size: 1024, inset: 0, opaque: true)
        .write(to: ios.appendingPathComponent("AppIcon.png"))
}
try part("tile").detach()
svg.attribute(forName: "viewBox")?.stringValue = "4 4 120 120"
try part("currents").attribute(forName: "fill")?.stringValue = "#D23F1E"
let currents = Data((svg.xmlString(options: .nodePrettyPrint) + "\n").utf8)
if !macOnly {
    try currents.write(to: source.deletingLastPathComponent().appendingPathComponent("currents.svg"))
}
try render(currents, size: 256, inset: 0).write(to: assets.appendingPathComponent("cantrip-currents.png"))

func template(recording: Bool = false) -> Data {
    // Give the recording dot a clear notch of its own. Template images
    // have only alpha, so this must also be legible without a red tint.
    let scale = recording ? #"transform="translate(0 4) scale(.85)""# : ""
    let dot = recording ? #"<circle cx="109" cy="109" r="20"/>"# : ""
    return Data("""
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="3 2 128 128">
      <path \(scale) d="\(outline)"/>\(dot)
    </svg>
    """.utf8)
}
for state in ["idle", "recording"] {
    let data = try render(template(recording: state == "recording"), size: 36, inset: 1)
    try data.write(to: assets.appendingPathComponent("cantrip-menubar-\(state)@2x.png"))
}

extension Data {
    mutating func appendInteger<T: FixedWidthInteger>(_ value: T) {
        Swift.withUnsafeBytes(of: value) { append(contentsOf: $0) }
    }
}

// Linux and Windows share a monochrome 32px tray bitmap.
func writeTray() throws {
    let mono = try render(template(), size: 32, inset: 0)
    guard let tray = NSBitmapImageRep(data: mono) else { throw CocoaError(.fileReadCorruptFile) }
    var rgba = Data()
    for y in 0..<32 {
        for x in 0..<32 {
            guard let alpha = tray.colorAt(x: x, y: y)?.alphaComponent else { throw CocoaError(.fileReadCorruptFile) }
            rgba.append(contentsOf: [255, 255, 255, UInt8((alpha * 255).rounded())])
        }
    }
    try rgba.write(to: assets.appendingPathComponent("cantrip-tray-32.rgba"))
}

// Linux's icon installer only updates files carrying this legacy ownership marker.
func writeLinuxIcons() throws {
    let marker = "X-Hex-Managed=true"
    let symbolic = """
    <svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 128 128" width="32" height="32">
      <!-- \(marker) -->
      <style id="current-color-scheme" type="text/css">.ColorScheme-Text { color:#ffffff; }</style>
      <path class="ColorScheme-Text" fill="currentColor" d="\(outline)"/>
    </svg>

    """
    try Data(symbolic.utf8).write(to: root.appendingPathComponent("resources/linux/cantrip-symbolic.svg"))
    let comment = Data("tEXtComment\0\(marker)".utf8)
    let crc = comment.withUnsafeBytes {
        UInt32(crc32(0, $0.bindMemory(to: UInt8.self).baseAddress, UInt32(comment.count)))
    }
    var chunk = Data()
    chunk.appendInteger(UInt32(comment.count - 4).bigEndian) // exclude the tEXt type
    chunk.append(comment)
    chunk.appendInteger(crc.bigEndian)
    for px in [16, 24, 32, 48, 64, 128, 256, 512] {
        var png = try render(master, size: px, inset: 0)
        png.insert(contentsOf: chunk, at: 33) // immediately after the PNG signature and IHDR
        let folder = "packaging/linux/icons/hicolor/\(px)x\(px)/apps"
        try png.write(to: root.appendingPathComponent("\(folder)/io.mistystep.cantrip.png"))
    }
}

// A Windows ICO is a little-endian directory followed by each PNG at its own resolution.
func writeWindowsIcon() throws {
    let sizes = [256, 64, 48, 40, 32, 24, 20, 16]
    var ico = Data([0, 0, 1, 0, UInt8(sizes.count), 0])
    var images = Data()
    for px in sizes {
        let png = try render(master, size: px, inset: 0)
        let width = UInt8(truncatingIfNeeded: px) // 0 encodes 256 pixels
        ico.append(contentsOf: [width, width, 0, 0, 1, 0, 32, 0])
        ico.appendInteger(UInt32(png.count).littleEndian)
        ico.appendInteger(UInt32(6 + 16 * sizes.count + images.count).littleEndian)
        images.append(png)
    }
    try (ico + images).write(to: root.appendingPathComponent("resources/windows/cantrip.ico"))
}

if !macOnly {
    try writeTray()
    try writeLinuxIcons()
    try writeWindowsIcon()
}
