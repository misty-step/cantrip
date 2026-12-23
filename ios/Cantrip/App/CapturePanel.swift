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
    var syncing = false
    var paired = false
    var meter: InputMeter? = nil
    var saving = false
    var resting = false
    var press: () -> Void

    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(\.verticalSizeClass) private var vertical

    private var storageHint: String {
        if syncing {
            return linked ? "New notes sync to your account and copy to Files." : "New notes sync to your account."
        }
        if linked { return "Completed notes also copy to Files." }
        return paired ? "New notes are saved on this iPhone." : "Notes are saved on this iPhone. Share a copy to keep a backup."
    }

    var body: some View {
        VStack(spacing: seconds == nil ? 20 : 28) {
            if let seconds {
                recording(seconds)
            } else {
                cover
            }
            Button(action: press) {
                if asking {
                    ProgressView().accessibilityLabel(saving ? "Saving recording" : "Preparing microphone")
                } else if seconds == nil {
                    Label("Record", systemImage: "mic.fill")
                } else {
                    HStack(spacing: 10) {
                        RoundedRectangle(cornerRadius: 3).fill(Color(uiColor: Manaburn.accent)).frame(width: 15, height: 15)
                        Text("Stop")
                    }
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
        .animation(reduce ? nil : .easeOut(duration: 0.22), value: asking)
    }

    @ViewBuilder private var cover: some View {
        let once = Text("once.").font(.custom(Manaburn.italic, size: 56, relativeTo: .largeTitle))
            .foregroundStyle(Color.cantrip)
        Text("Say it \(once)")
            .font(.custom(Manaburn.display, size: 56, relativeTo: .largeTitle))
            .tracking(-0.8)
        Group {
            if asking {
                ParticleSignal(time: 0, level: 0, silent: true)
            } else if meter != nil && !resting {
                AmbientSignal()
            } else {
                ParticleSignal(time: 0, level: 0.72, silent: false, live: true)
            }
        }
        .frame(height: 124).accessibilityHidden(true)
        Text(asking ? (saving ? "Saving recording…" : "Preparing microphone…") : storageHint)
            .font(.detail).foregroundStyle(Color.muted)
            .frame(maxWidth: 268, minHeight: 40)
    }

    @ViewBuilder private func recording(_ seconds: Double) -> some View {
        let clock: Duration.TimeFormatStyle.Pattern = seconds >= 3600 ? .hourMinuteSecond : .minuteSecond
        VStack(spacing: 10) {
            Text(noSound ? "No sound detected" : "Recording")
                .font(.custom(Manaburn.italic, size: 38, relativeTo: .largeTitle))
                .foregroundStyle(Color.cantrip)
                .contentTransition(.opacity)
            Text(Duration.seconds(seconds).formatted(.time(pattern: clock)))
                .font(.custom(Manaburn.mono, size: 52, relativeTo: .largeTitle))
                .tracking(-2)
                .contentTransition(reduce ? .identity : .numericText(countsDown: false))
                .animation(reduce ? nil : .easeOut(duration: 0.20), value: seconds)
                .lineLimit(1).minimumScaleFactor(0.5)
        }
        Group {
            if let meter {
                LiveSignal(meter: meter, silent: noSound)
            } else {
                ParticleSignal(time: seconds, level: level, silent: noSound, live: true)
            }
        }
        .frame(height: vertical == .compact ? 88 : 196)
        .accessibilityHidden(true)
        Label(noSound ? "Check your microphone. Recording continues." : source,
              systemImage: noSound ? "mic.slash" : "mic")
            .font(.detail).foregroundStyle(Color.muted)
            .frame(minHeight: 40)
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
