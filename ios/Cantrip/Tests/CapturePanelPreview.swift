import SwiftUI
import UIKit

/// A deterministic capture-panel sheet for manual comparison on Mac Catalyst.
@main struct CapturePanelPreview {
    @MainActor static func checkMeter() {
        let meter = InputMeter()
        meter.update(0, at: 0)
        precondition(!meter.audible && meter.sample(at: 1).phase == 0)
        meter.update(1, at: 1)
        let first = meter.sample(at: 1 + 1.0 / 60)
        let next = meter.sample(at: 1 + 1.0 / 30)
        precondition(first.level > 0.5 && next.level > first.level && next.phase > first.phase)
        meter.update(0.1, at: 1 + 1.0 / 30)
        let softer = meter.sample(at: 1.1)
        precondition(softer.phase > next.phase && softer.level < next.level)
        precondition(meter.sample(at: 2).phase == meter.sample(at: 5).phase)
        meter.update(.nan, at: 5)
        precondition(meter.audible && meter.sample(at: 5.02).level < softer.level)
        meter.update(0, at: 5.25)
        precondition(!meter.audible && meter.sample(at: 6).level == 0)
        meter.update(0.5, at: 6)
        precondition(meter.audible)
        meter.update(0, at: 7)
        precondition(meter.audible && meter.sample(at: 7.05).level > 0)
        meter.update(0, at: 7.25)
        precondition(!meter.audible && meter.sample(at: 30).phase == meter.sample(at: 7.25).phase)
    }

    @MainActor static func main() throws {
        checkMeter()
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
        try write(preview, path: CommandLine.arguments[1])
        if CommandLine.arguments.count > 2 {
            try write(library, path: CommandLine.arguments[2])
        }
    }

    @MainActor static func write(_ view: some View, path: String) throws {
        let renderer = ImageRenderer(content: view)
        renderer.scale = 1.5
        guard let data = renderer.uiImage?.pngData() else { throw CocoaError(.fileWriteUnknown) }
        try data.write(to: URL(fileURLWithPath: path))
    }

    // The list host is replaced for offscreen rendering. The rows and
    // capture controls are the production components with synthetic data.
    @MainActor static var library: some View {
        let date = Date(timeIntervalSince1970: 1_704_110_400)
        return HStack(spacing: 0) {
            ForEach(0..<2) { index in
                VStack(alignment: .leading, spacing: 0) {
                    CapturePanel(seconds: nil, level: 0, source: "", noSound: false, asking: false, message: nil,
                                 compact: true) {}
                    HStack(alignment: .firstTextBaseline) {
                        Text("Voice notes").font(.heading).foregroundStyle(Color.ink)
                        Spacer()
                        Text("54.6 MB").font(.metadata).foregroundStyle(Color.muted)
                    }.padding(.bottom, 8)
                    VStack(alignment: .leading, spacing: 0) {
                        NoteRow(title: "Weekend walk", date: date, length: "03:57",
                                interrupted: false, status: nil, busy: false)
                        Divider()
                        NoteRow(title: "Designing a pocket recorder", date: date.addingTimeInterval(-4522),
                                length: "21:00", interrupted: true, status: nil, busy: false)
                        Divider()
                        NoteRow(title: "Where to plant the basil", date: date.addingTimeInterval(-7322),
                                length: "03:36", interrupted: false,
                                status: "No speech detected. Audio saved.", busy: false)
                    }
                    .padding(.horizontal, 14).background(Color.surface, in: RoundedRectangle(cornerRadius: 22))
                }
                .padding(.horizontal, 20).padding(.bottom, 24).frame(width: 390).background(Color.canvas)
                .environment(\.colorScheme, index == 0 ? .light : .dark)
            }
        }
    }
}
