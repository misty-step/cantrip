#!/usr/bin/env swift
// Generate Mac assets from the website's vector master with AppKit.
import AppKit

let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
let assets = root.appendingPathComponent("assets/icons")
let source = root.appendingPathComponent("site/cantrip/mark.svg")
let fm = FileManager.default
let temp = fm.temporaryDirectory.appendingPathComponent(UUID().uuidString)
let iconset = temp.appendingPathComponent("Cantrip.iconset")
try fm.createDirectory(at: iconset, withIntermediateDirectories: true)
defer { try? fm.removeItem(at: temp) }

func render(_ svg: Data, size: Int, inset: Int) throws -> Data {
    guard let image = NSImage(data: svg),
          let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: size, pixelsHigh: size,
              bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
              colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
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

// Crop the tile margin and let AppKit tint the foreground on any desktop.
let document = try XMLDocument(data: master)
func part(_ id: String) throws -> XMLElement {
    guard let element = try document.nodes(forXPath: "//*[@id='\(id)']").first as? XMLElement
    else { throw CocoaError(.fileReadCorruptFile) }
    return element
}
try part("tile").detach()
document.rootElement()?.attribute(forName: "viewBox")?.stringValue = "4 4 24 24"
for id in ["letter", "spark"] {
    try part(id).attribute(forName: "fill")?.stringValue = "black"
}
for state in ["idle", "recording"] {
    if state == "recording" {
        try part("spark").detach()
        document.rootElement()?.addChild(try XMLElement(xmlString: "<circle cx='21' cy='16' r='4'/>"))
    }
    let data = try render(document.xmlData, size: 36, inset: 2)
    try data.write(to: assets.appendingPathComponent("cantrip-menubar-\(state)@2x.png"))
}
