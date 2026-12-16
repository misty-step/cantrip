import SwiftUI
import UIKit

/// Render the actual Lock Screen content offscreen. Only the widget host,
/// system timer and intent are replaced.
@main struct RecordingBannerPreview {
    @MainActor static func main() throws {
        let assets = URL(fileURLWithPath: "../../assets", isDirectory: true)
        let files = try FileManager.default.contentsOfDirectory(at: assets.appending(path: "fonts"),
                                                                includingPropertiesForKeys: nil)
        Manaburn.register(files.filter { $0.pathExtension == "ttf" })
        guard let icon = UIImage(contentsOfFile: assets.appending(path: "icons/cantrip-currents.png").path)
        else { throw CocoaError(.fileReadUnknown) }
        let rows = VStack(spacing: 0) {
            ForEach(-1..<3) { state in
                RecordingBanner(stale: state == 2, noSound: state == 1,
                                elapsed: state < 0 ? nil : Text("01:17:42"),
                                image: Image(uiImage: icon)) {
                    Button(action: {}) { StopLabel() }
                }
                .frame(width: 340)
                .background(Color(uiColor: Manaburn.canvas))
                .environment(\.colorScheme, state == 1 ? .dark : .light)
            }
        }
        let renderer = ImageRenderer(content: rows)
        renderer.scale = 2
        guard let data = renderer.uiImage?.pngData() else { throw CocoaError(.fileWriteUnknown) }
        try data.write(to: URL(fileURLWithPath: CommandLine.arguments[1]))
    }
}
