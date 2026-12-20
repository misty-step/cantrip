import SwiftUI

struct Mark: View {
    var warning: Bool
    var image = Image(uiImage: Manaburn.mark)

    var body: some View {
        Group {
            if warning {
                Image(systemName: "exclamationmark.triangle.fill")
            } else {
                image.renderingMode(.template).resizable().scaledToFit()
            }
        }
        .frame(width: 20, height: 20)
        .foregroundStyle(Color(uiColor: Manaburn.accent))
        .accessibilityHidden(true)
    }
}

extension Text {
    func recordingTime() -> some View {
        font(.custom(Manaburn.mono, size: 14, relativeTo: .footnote))
            .monospacedDigit().lineLimit(1).minimumScaleFactor(0.7)
    }
}

struct StopLabel: View {
    var body: some View {
        Text("Stop")
            .font(.custom(Manaburn.bold, size: 17, relativeTo: .headline))
            .padding(.horizontal, 20)
            .frame(minHeight: 44)
            .foregroundStyle(Color(uiColor: Manaburn.canvas))
            .background(Color(uiColor: Manaburn.ink), in: Capsule())
    }
}

struct RecordingBanner<Stop: View>: View {
    let stale: Bool
    let noSound: Bool
    let elapsed: Text?
    var image = Image(uiImage: Manaburn.mark)
    @ViewBuilder let stop: () -> Stop

    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(\.colorScheme) private var appearance
    @Environment(\.dynamicTypeSize) private var typeSize

    private var status: LocalizedStringKey {
        if stale { return "Check Cantrip" }
        if noSound { return "No sound detected" }
        return elapsed == nil ? "Starting…" : "Recording"
    }

    private var stage: Int {
        if stale { return 3 }
        if noSound { return 2 }
        return elapsed == nil ? 0 : 1
    }

    // WidgetKit snapshots content on changes. Rasterize the same field once
    // for that state. No display timer, audio data or per-frame activity updates.
    private var current: some View {
        let print = ParticleSignal(time: stage == 0 ? 0 : 1.7, level: stage == 0 ? 0.1 : 0.92,
                                   silent: stale || noSound)
            .frame(width: 128, height: stage == 0 ? 24 : 58)
            .environment(\.colorScheme, appearance)
        let renderer = ImageRenderer(content: print)
        renderer.scale = 2
        return Group {
            if let bitmap = renderer.uiImage {
                Image(uiImage: bitmap).resizable().scaledToFit()
            } else {
                Mark(warning: stale || noSound, image: image)
            }
        }
    }

    var body: some View {
        HStack(spacing: 10) {
            VStack(alignment: .leading, spacing: 2) {
                Text(status)
                    .font(.custom(Manaburn.italic, size: 26, relativeTo: .headline))
                    .foregroundStyle(Color(uiColor: Manaburn.action))
                    .contentTransition(.opacity)
                    .fixedSize(horizontal: false, vertical: true)
                if !stale, let elapsed {
                    elapsed.recordingTime()
                        .frame(maxWidth: 96, alignment: .leading)
                        .contentTransition(.numericText(countsDown: false))
                }
            }
            .layoutPriority(1)
            if typeSize.isAccessibilitySize {
                Spacer(minLength: 0)
            } else {
                current
                    .id(stage)
                    .transition(reduce ? .identity : .opacity.combined(with: .scale(scale: 0.82)))
                    .frame(minWidth: 0, maxWidth: .infinity, maxHeight: 58)
                    .accessibilityHidden(true)
            }
            stop()
                .buttonStyle(.plain)
                .fixedSize()
                .accessibilityLabel("Stop recording")
        }
        .animation(reduce ? nil : .easeOut(duration: 0.4), value: stage)
        .foregroundStyle(Color(uiColor: Manaburn.ink))
        .padding(16)
    }
}
