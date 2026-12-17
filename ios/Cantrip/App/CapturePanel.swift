import SwiftUI

struct CapturePanel: View {
    let seconds: Double?
    let level: Double
    let source: String
    let noSound: Bool
    let asking: Bool
    let message: String?
    var linked = false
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
            ParticleSignal(time: seconds, level: level, silent: noSound)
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
                Text(linked ? "Completed notes also copy to Files."
                            : "Notes stay on this iPhone. Share a copy to keep a backup.")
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

/// Meter updates drive the live frame. The cover and quiet state have no clock.
private struct ParticleSignal: View {
    let time: Double?
    let level: Double
    let silent: Bool
    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(\.colorScheme) private var appearance

    var body: some View {
        let energy = time == nil ? 1.0 : min(1, max(0, level))
        let voice = reduce && time != nil ? 0.7 : sqrt(energy)
        let clock = 1.15 + (reduce ? 0 : (time ?? 0) * 0.72)
        let inks = appearance == .dark ? Stipple.slate : Stipple.paper
        Canvas { context, size in
            let sx = size.width / 288
            let sy = size.height / 46
            if silent && time != nil {
                var rule = Path()
                for i in -30...30 {
                    let r = 1.4 - 0.03 * Double(abs(i))
                    rule.addEllipse(in: CGRect(x: size.width / 2 + Double(i) * 4 * sx - r,
                                               y: size.height / 2 - r, width: 2*r, height: 2*r))
                }
                context.fill(rule, with: .color(.muted))
                return
            }
            var paths = [Path(), Path(), Path()]
            let scale = sqrt(sx * sy)
            for i in 0..<Stipple.count {
                guard let (x, y, radius) = Stipple.point(i, t: clock, voice: voice) else { continue }
                let r = radius * scale
                paths[i % 3].addEllipse(in: CGRect(x: (144 + x) * sx - r, y: (23 + y) * sy - r,
                                                   width: r * 2, height: r * 2))
            }
            context.opacity = reduce ? 0.56 + sqrt(energy) * 0.44 : 1
            for (path, hex) in zip(paths, inks) {
                let color = Color(red: Double(hex >> 16) / 255, green: Double(hex >> 8 & 255) / 255,
                                  blue: Double(hex & 255) / 255)
                context.fill(path, with: .color(color))
            }
        }
    }
}
