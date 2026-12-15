import SwiftUI

struct CapturePanel: View {
    let seconds: Double?
    let level: Double
    let source: String
    let noSound: Bool
    let asking: Bool
    let message: String?
    var press: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduce

    var body: some View {
        VStack(spacing: 20) {
            if let seconds {
                let clock: Duration.TimeFormatStyle.Pattern = seconds >= 3600 ? .hourMinuteSecond : .minuteSecond
                Text(Duration.seconds(seconds).formatted(.time(pattern: clock)))
                    .font(.custom(Manaburn.mono, size: 44, relativeTo: .largeTitle))
                    .contentTransition(reduce ? .identity : .numericText())
                    .lineLimit(1).minimumScaleFactor(0.6)
            } else {
                let once = Text("once.").font(.custom(Manaburn.italic, size: 56, relativeTo: .largeTitle))
                    .foregroundStyle(Color.cantrip)
                Text("Say it \(once)")
                    .font(.custom(Manaburn.display, size: 56, relativeTo: .largeTitle))
                    .tracking(-0.8)
            }
            Currents(level: seconds == nil ? 1 : noSound ? 0 : level, time: seconds ?? 0)
                .frame(height: 112)
                .accessibilityHidden(true)
            if seconds != nil {
                VStack(spacing: 4) {
                    Label(noSound ? "No sound detected" : "Recording", systemImage: noSound ? "mic.slash" : "mic")
                        .font(.control)
                        .foregroundStyle(noSound ? Color.cantrip : .ink)
                    Text(noSound ? "Check your microphone. Recording continues." : source)
                        .font(.detail).foregroundStyle(Color.muted)
                }
            } else {
                Text("Notes stay on this iPhone. Share a copy to keep a backup.")
                    .font(.detail).foregroundStyle(Color.muted)
                    .frame(maxWidth: 268)
            }
            Button(action: press) {
                if asking {
                    ProgressView().accessibilityLabel("Waiting for microphone access")
                } else {
                    Label(seconds == nil ? "Record" : "Stop", systemImage: seconds == nil ? "mic.fill" : "stop.fill")
                }
            }
            .buttonStyle(CantripButton(primary: true))
            .disabled(asking)
            if let message { Text(message).font(.detail).foregroundStyle(Color.cantrip) }
        }
        .foregroundStyle(Color.ink)
        .lineLimit(nil)
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity)
        .multilineTextAlignment(.center)
        .padding(.vertical, 24)
        .animation(reduce ? nil : .timingCurve(0.23, 1, 0.32, 1, duration: 0.22), value: seconds == nil)
    }
}

/// Reuse the recorder’s meter ticks. The idle print costs no animation loop.
/// Silence is a single broken rule. Reduced Motion holds the active print still.
private struct Currents: View {
    let level: Double
    let time: Double
    @Environment(\.accessibilityReduceMotion) private var reduce

    var body: some View {
        let t = reduce ? 0 : time * 0.48
        let gain = reduce && level > 0 ? 0.72 : level
        Canvas { context, size in
            let step = 1.25
            let width = max(1, Int(size.width / step))
            let height = max(1, Int(size.height / step))
            var paths = [Path(), Path()]
            for column in 0..<width {
                let u = Double(column) / Double(width)
                let fade = min(1, 8 * min(u, 1 - u))
                let x = Double(column) * step
                guard gain > 0 else {
                    if Self.threshold(column, height / 2) < fade * 0.78 {
                        paths[1].addRect(CGRect(x: x, y: size.height / 2, width: 1, height: step))
                    }
                    continue
                }
                // The desktop’s two-ink print, scaled to the input.
                let phase = 11.3 * u + 0.65 * sin(4.8 * u - t)
                let low = 0.053 * sin(phase - 0.85)
                let swell = 0.31 * sin(phase + 0.38) * (0.89 + 0.11 * cos(2.9 * phase))
                let undertow = -0.24 * cos(phase * 0.79 + 1.65 + 0.4 * sin(t))
                let high = 0.16 * sin(phase * 1.65 - 0.25)
                let curves = [
                    (high + low, undertow, 1, 0.64),
                    (undertow, swell, 0, 0.98),
                    (swell, high - low, 1, 1.15),
                ]
                for (a, b, ink, strength) in curves {
                    let pressure = 0.67 + 0.33 * sin(phase * 1.8 + 2.7 * Double(ink))
                    for stroke in 0..<10 {
                        let f = Double(stroke) / 10
                        let curl = a + (b - a) * 0.86 * f + f * 0.055 * sin(phase * 1.7 + 5 * f)
                        let y = Double(height) * (0.5 + gain * curl)
                        let breadth = stroke == 0 ? 1.1 + 1.7 * pressure : 0.76 + 0.28 * cos(phase + Double(stroke))
                        let power = stroke == 0 ? 1.28 : (1 - f) * (0.74 + 0.22 * cos(Double(stroke) * 1.4))
                        let start = max(0, Int(y - 4 * breadth))
                        let end = min(height, Int(y + 4 * breadth))
                        for row in start..<end {
                            let d = abs(Double(row) - y) / breadth
                            let tone = strength * fade * power * (exp(-d) + 0.24 * exp(-5 * d))
                            guard tone > Self.threshold(column, row) else { continue }
                            let side = tone > 0.37 ? step : 0.75
                            paths[ink].addRect(CGRect(x: x, y: Double(row) * step, width: side, height: side))
                        }
                    }
                }
            }
            context.fill(paths[0], with: .color(.ink))
            context.fill(paths[1], with: .color(Color(uiColor: Manaburn.accent)))
        }
    }

    /// Manaburn’s 8×8 Bayer screen in device-independent cells.
    private static func threshold(_ column: Int, _ row: Int) -> Double {
        let y = row & 7
        let x = (column & 7) ^ y
        let high = ((x & 1) << 5) | ((y & 1) << 4)
        let middle = ((x & 2) << 2) | ((y & 2) << 1)
        let low = ((x & 4) >> 1) | ((y & 4) >> 2)
        return (Double(high | middle | low) + 0.5) / 64
    }
}
