import ActivityKit
import AppIntents
import SwiftUI
import WidgetKit

@main
struct CantripWidgets: WidgetBundle {
    var body: some Widget {
        RecordingWidget()
        RecordingControl()
    }
}

private struct RecordingControl: ControlWidget {
    var body: some ControlWidgetConfiguration {
        StaticControlConfiguration(kind: "io.mistystep.cantrip.mobile.record") {
            ControlWidgetButton(action: ToggleRecordingIntent()) {
                Label("Record", systemImage: "mic.fill")
                Text("Cantrip")
            }
        }
        .displayName("Record with Cantrip")
        .description("Press once to record, then again to save and transcribe.")
    }
}

private struct RecordingWidget: Widget {
    var body: some WidgetConfiguration {
        ActivityConfiguration(for: RecordingSession.self) { context in
            banner(context)
                .activityBackgroundTint(Color(uiColor: Manaburn.canvas))
                .activitySystemActionForegroundColor(Color(uiColor: Manaburn.ink))
        } dynamicIsland: { context in
            DynamicIsland {
                DynamicIslandExpandedRegion(.bottom) {
                    banner(context)
                        .environment(\.colorScheme, .dark)
                }
            } compactLeading: {
                Mark(warning: context.isStale || context.state.noSound)
            } compactTrailing: {
                if context.isStale {
                    Image(systemName: "questionmark")
                } else if let start = context.state.started {
                    Text(timerInterval: start...Date.distantFuture, countsDown: false)
                        .recordingTime()
                        .frame(width: 54)
                } else {
                    Image(systemName: "ellipsis")
                }
            } minimal: {
                Mark(warning: context.isStale || context.state.noSound)
            }
            .keylineTint(Color(uiColor: Manaburn.accent))
        }
    }

    private func banner(_ context: ActivityViewContext<RecordingSession>) -> some View {
        RecordingBanner(
            stale: context.isStale,
            noSound: context.state.noSound,
            elapsed: context.state.started.map { Text(timerInterval: $0...Date.distantFuture, countsDown: false) }
        ) {
            Button(intent: StopRecordingIntent(token: context.attributes.token)) { StopLabel() }
        }
    }
}
