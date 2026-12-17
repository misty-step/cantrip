import Combine
import SwiftUI

struct CapturePanel: View {
    let seconds: Double?
    let level: Double
    let source: String
    let noSound: Bool
    let asking: Bool
    let message: String?
    var linked = false
    var meter: InputMeter? = nil
    var saving = false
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
            Group {
                if let meter, seconds != nil {
                    LiveSignal(meter: meter, silent: noSound)
                } else {
                    // The cover and snapshot fixtures have no display loop.
                    ParticleSignal(time: seconds, level: level, silent: noSound)
                }
            }
            .frame(height: 112)
            .accessibilityHidden(true)
            if saving {
                Text("Saving recording…").font(.control)
            } else if seconds != nil {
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
                    ProgressView().accessibilityLabel(saving ? "Saving recording" : "Preparing microphone")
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

/// The notebook only needs to know about recording and elapsed whole seconds.
/// Sample a small, continuous envelope here at display cadence. Publish only
/// transitions into and out of silence, so a quiet field can stop rendering.
@MainActor final class InputMeter: ObservableObject {
    @Published private(set) var audible = false
    private var phase = 0.0
    private var from = 0.0
    private var target = 0.0
    private var changed = 0.0

    var level: Double {
        get { target }
        set { update(newValue, at: ProcessInfo.processInfo.systemUptime) }
    }

    func update(_ value: Double, at now: Double) {
        let current = sample(at: now)
        phase = current.phase
        from = current.level
        target = value.isFinite ? min(1, max(0, value)) : 0
        changed = now
        // Let the envelope settle over several frames. A small gap between
        // syllables must not tear down and recreate the display clock.
        let active = target > 0 || from > 0.008
        if audible != active { audible = active }
    }

    func sample(at now: Double) -> (phase: Double, level: Double) {
        guard audible else { return (phase, 0) }
        // A delayed audio callback must not let a frozen level animate forever.
        let dt = min(0.25, max(0, now - changed))
        let response = target > from ? 0.018 : (target == 0 ? 0.045 : 0.075)
        let energy = target + (from - target) * exp(-dt / response)
        return (phase + dt * (0.68 + 0.76 * target), energy)
    }
}

private struct LiveSignal: View {
    @ObservedObject var meter: InputMeter
    let silent: Bool
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reduce

    var body: some View {
        if silent || !meter.audible {
            ParticleSignal(time: 0, level: 0, silent: true)
        } else {
            TimelineView(.animation(minimumInterval: reduce ? 1.0 / 15 : 1.0 / 60,
                                    paused: scene != .active)) { _ in
                let frame = meter.sample(at: ProcessInfo.processInfo.systemUptime)
                ParticleSignal(time: frame.phase, level: frame.level, silent: false, live: true)
            }
        }
    }
}

private struct ParticleSignal: View {
    let time: Double?
    let level: Double
    let silent: Bool
    var live = false
    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(\.colorScheme) private var appearance

    var body: some View {
        let energy = time == nil ? 1.0 : min(1, max(0, level))
        let voice = reduce && time != nil ? 0.7 : sqrt(energy)
        let clock = 1.15 + (reduce ? 0 : (time ?? 0) * (live ? 1.0 : 0.72))
        let gain = live && !reduce ? voice : 1.0
        let quiet = silent && time != nil
        let intensity = reduce ? 0.56 + sqrt(energy) * 0.44 : 1.0
        let inks = appearance == .dark ? Stipple.slate : Stipple.paper
        Canvas(rendersAsynchronously: live) { context, size in
            let sx = size.width / 288
            let sy = size.height / 46
            if quiet {
                var rule = Path()
                for i in -30...30 {
                    let r = 1.4 - 0.03 * Double(abs(i))
                    rule.addEllipse(in: CGRect(x: size.width / 2 + Double(i) * 4 * sx - r,
                                               y: size.height / 2 - r, width: 2*r, height: 2*r))
                }
                context.fill(rule, with: .color(.muted))
                return
            }
            let paths = [CGMutablePath(), CGMutablePath(), CGMutablePath()]
            // Sample evenly across all three colors in motion. The cover
            // uses the full print. Conserve ink area as the density changes.
            let step = live ? 2 : 1
            let scale = sqrt(sx * sy * Double(step))
            for i in stride(from: 0, to: Stipple.count, by: step) {
                guard let (x, y, radius) = Stipple.point(i, t: clock, voice: voice) else { continue }
                let r = radius * scale
                paths[i % 3].addEllipse(in: CGRect(x: (144 + x) * sx - r, y: (23 + y * gain) * sy - r,
                                                   width: r * 2, height: r * 2))
            }
            context.opacity = intensity
            for (path, hex) in zip(paths, inks) {
                let color = Color(red: Double(hex >> 16) / 255, green: Double(hex >> 8 & 255) / 255,
                                  blue: Double(hex & 255) / 255)
                context.fill(Path(path), with: .color(color))
            }
        }
    }
}
