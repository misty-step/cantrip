import SwiftUI
import UIKit

extension Color {
    static let cantrip = Color(uiColor: UIColor { theme in
        theme.userInterfaceStyle == .dark
            ? UIColor(red: 1, green: 0.51, blue: 0.33, alpha: 1)
            : UIColor(red: 0.67, green: 0.19, blue: 0.06, alpha: 1)
    })
}

struct CapturePanel: View {
    let seconds: Double?
    let level: Double
    let source: String
    let noSound: Bool
    let asking: Bool
    let message: String?
    var press: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(\.colorScheme) private var scheme

    var body: some View {
        VStack(spacing: 18) {
            if let seconds {
                Text(Duration.seconds(seconds).formatted(.time(pattern: .minuteSecond)))
                    .font(.largeTitle.monospacedDigit())
            } else {
                Text("Say it \(Text("once.").italic().foregroundStyle(Color.cantrip))")
                    .font(.system(.largeTitle, design: .serif))
            }
            Signal(level: seconds == nil ? nil : level).frame(height: 78).accessibilityHidden(true)
            if seconds != nil {
                VStack(spacing: 6) {
                    Label(noSound ? "No sound detected" : "Recording", systemImage: noSound ? "mic.slash" : "mic")
                        .font(.headline)
                        .foregroundStyle(noSound ? Color.cantrip : Color.primary)
                    Text(noSound ? "Check your microphone. Recording continues." : source)
                        .font(.subheadline).foregroundStyle(Color.primary.opacity(0.76))
                }
            } else {
                Text("Audio and transcripts stay on this iPhone. Share a copy to keep a backup.")
                    .font(.subheadline).foregroundStyle(Color.primary.opacity(0.76))
            }
            Button(action: press) {
                Label(seconds == nil ? "Record" : "Stop", systemImage: seconds == nil ? "mic.fill" : "stop.fill")
                    .font(.headline)
                    .foregroundStyle(scheme == .dark ? Color.black : .white)
                    .frame(minWidth: 144, minHeight: 50)
                    .background(scheme == .dark ? Color.white : .black, in: Capsule())
            }
            .buttonStyle(.plain)
            .disabled(asking)
            if let message { Text(message).foregroundStyle(Color.cantrip) }
        }
        .frame(maxWidth: .infinity)
        .multilineTextAlignment(.center)
        .padding(.vertical, 24)
        .animation(reduce ? nil : .easeOut(duration: 0.18), value: seconds == nil)
    }
}

/// A static print at rest. Once recording, zero energy is a flat line.
private struct Signal: View {
    let level: Double?
    @Environment(\.accessibilityReduceMotion) var reduce

    var body: some View {
        Canvas { context, size in
            let magnitude = level ?? 0.78
            let height = reduce && magnitude > 0 ? 0.55 : magnitude
            for strand in 0...2 {
                let ink: Color = [.cantrip, .primary, .orange][strand]
                for x in stride(from: 0.0, to: Double(size.width), by: 2.0) {
                    let t = x / Double(size.width)
                    let angle = 12 * t + Double(strand) * 2.0
                    let wave = sin(angle) * sin(Double.pi * t)
                    let center = size.height * (0.5 + wave * height * 0.44)
                    for step in -3...3 {
                        let band = abs(step)
                        guard band == 0 || (height > 0 && (Int(x) / 2 + step) % (band + 1) == 0) else { continue }
                        let y = center + Double(step * 2)
                        let opacity = (0.34 + 0.66 * magnitude) / Double(1 + band)
                        context.fill(Path(CGRect(x: x, y: y, width: 1.5, height: 1.5)),
                                     with: .color(ink.opacity(opacity)))
                    }
                }
            }
        }
    }
}
