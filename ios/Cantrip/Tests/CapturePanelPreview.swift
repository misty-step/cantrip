import SwiftUI
import UIKit

/// A deterministic capture-panel sheet for manual comparison on Mac Catalyst.
@main struct CapturePanelPreview {
    @MainActor static func main() throws {
        let preview = VStack(spacing: 0) {
            ForEach(0..<3) { state in
                CapturePanel(seconds: state == 0 ? nil : 18.23, level: state == 2 ? 0 : 0.7,
                             source: "Microphone", noSound: state == 2, asking: false, message: nil) {}
                    .padding(.horizontal, 20).frame(width: 390)
                    .background(state == 1 ? Color.black : .white)
                    .environment(\.colorScheme, state == 1 ? .dark : .light)
            }
        }
        let renderer = ImageRenderer(content: preview)
        renderer.scale = 1.5
        guard let data = renderer.uiImage?.pngData() else { throw CocoaError(.fileWriteUnknown) }
        try data.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
    }
}
