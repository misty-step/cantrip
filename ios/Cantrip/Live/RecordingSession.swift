import ActivityKit
import AppIntents
import Foundation

/// An opaque ID ties a Stop button to one recording. No note path, title,
/// transcript or input device name crosses the extension boundary.
struct RecordingSession: ActivityAttributes {
    struct ContentState: Codable, Hashable, Sendable {
        let started: Date?
        let noSound: Bool
    }

    let token: String
}

// LiveActivityIntent runs in the app process, even when the button is
// rendered in the widget extension. Only the app links the recorder.
struct ToggleRecordingIntent: AudioRecordingIntent, LiveActivityIntent {
    static let title: LocalizedStringResource = "Toggle recording"
    static let description = IntentDescription(
        "Hold the Action button to record. Hold again to save and transcribe."
    )
    // The phone is usually locked. This shows and reads nothing.
    static let authenticationPolicy = IntentAuthenticationPolicy.alwaysAllowed

    func perform() async throws -> some IntentResult {
        #if !CANTRIP_WIDGET
        try await Recorder.shared.toggleFromShortcut()
        #endif
        return .result()
    }
}

struct StopRecordingIntent: LiveActivityIntent {
    static let title: LocalizedStringResource = "Stop recording"
    static let isDiscoverable = false
    static let authenticationPolicy = IntentAuthenticationPolicy.alwaysAllowed

    @Parameter(title: "Recording") var token: String

    init() {}
    init(token: String) { self.token = token }

    func perform() async throws -> some IntentResult {
        #if !CANTRIP_WIDGET
        await Recorder.shared.stopActivity(token: token)
        #endif
        return .result()
    }
}

#if !CANTRIP_WIDGET
struct CantripShortcuts: AppShortcutsProvider {
    static var appShortcuts: [AppShortcut] {
        AppShortcut(
            intent: ToggleRecordingIntent(),
            phrases: ["Record with \(.applicationName)", "Toggle recording in \(.applicationName)"],
            shortTitle: "Toggle recording",
            systemImageName: "mic.fill"
        )
    }
}
#endif
