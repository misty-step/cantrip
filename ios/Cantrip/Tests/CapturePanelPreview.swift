import SwiftUI
import UIKit

/// A deterministic capture-panel sheet for manual comparison on Mac Catalyst.
@main struct CapturePanelPreview {
    @MainActor static func main() throws {
        let path = URL(fileURLWithPath: "../../assets/fonts", isDirectory: true)
        let fonts = try FileManager.default.contentsOfDirectory(at: path, includingPropertiesForKeys: nil)
        Manaburn.register(fonts.filter { $0.pathExtension == "ttf" })
        for face in [Manaburn.display, Manaburn.italic, Manaburn.regular, Manaburn.bold, Manaburn.mono] {
            precondition(UIFont(name: face, size: 17) != nil, "Missing font \(face)")
        }
        let preview = VStack(spacing: 0) {
            ForEach(0..<3) { state in
                CapturePanel(seconds: state == 0 ? nil : 18.23, level: state == 2 ? 0 : 0.7,
                             source: "Microphone", noSound: state == 2, asking: false, message: nil) {}
                    .padding(.horizontal, 20).frame(width: 390)
                    .background(Color.canvas)
                    .environment(\.colorScheme, state == 1 ? .dark : .light)
            }
        }
        let renderer = ImageRenderer(content: preview)
        renderer.scale = 1.5
        guard let data = renderer.uiImage?.pngData() else { throw CocoaError(.fileWriteUnknown) }
        try data.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
    }
}
