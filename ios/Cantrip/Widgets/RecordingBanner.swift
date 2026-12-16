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

    private var status: LocalizedStringKey {
        if stale { return "Check Cantrip" }
        if noSound { return "No sound detected" }
        return elapsed == nil ? "Starting…" : "Recording"
    }

    var body: some View {
        HStack(spacing: 12) {
            Mark(warning: stale || noSound, image: image)
            VStack(alignment: .leading, spacing: 4) {
                Text(status)
                    .font(.custom(Manaburn.bold, size: 17, relativeTo: .headline))
                if !stale, let elapsed { elapsed.recordingTime() }
            }
            Spacer(minLength: 4)
            stop()
                .buttonStyle(.plain)
                .accessibilityLabel("Stop recording")
        }
        .foregroundStyle(Color(uiColor: Manaburn.ink))
        .padding(16)
    }
}
