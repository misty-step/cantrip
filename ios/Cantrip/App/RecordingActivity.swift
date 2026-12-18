import ActivityKit
import UIKit

/// The lock screen's clock ticks independently. Publish only changes in
/// signal state and a periodic heartbeat to detect an interrupted process.
@MainActor final class RecordingActivity {
    private typealias Session = Activity<RecordingSession>
    private var current: Session?
    private var required = false
    private var pending: String?
    private var lastUpdate: Date = .distantPast
    private var started: Date?
    private var silent = false

    var token: String? { current?.attributes.token ?? pending }

    init() {
        // Only end sessions observed at launch. A new recording may begin
        // before ActivityKit finishes dismissing the previous one.
        Self.dismiss(ids: Session.activities.map(\.id))
    }

    func startShortcut() -> Bool {
        required = true
        started = nil
        silent = false
        lastUpdate = Date()
        guard ActivityAuthorizationInfo().areActivitiesEnabled else { return false }
        current = try? Session.request(
            attributes: RecordingSession(token: UUID().uuidString),
            content: Self.content(started: nil, noSound: false, now: lastUpdate)
        )
        return current != nil
    }

    // Requesting a foreground activity may block. A late reply after Stop
    // belongs to the old take, even if another recording has already started.
    func startForeground() async {
        let token = UUID().uuidString
        pending = token
        let result = await Self.request(token: token)
        guard pending == token else {
            if let result { Self.dismiss(ids: [result.id]) }
            return
        }
        pending = nil
        started = nil
        silent = false
        lastUpdate = Date()
        current = result
    }

    @concurrent private static func request(token: String) async -> Session? {
        guard ActivityAuthorizationInfo().areActivitiesEnabled else { return nil }
        return try? Session.request(
            attributes: RecordingSession(token: token),
            content: content(started: nil, noSound: false, now: Date())
        )
    }

    /// A background shortcut must retain its Live Activity while recording.
    /// Dismissing an optional in-app activity leaves in-app capture alone.
    func update(recorded: TimeInterval, noSound: Bool) -> Bool {
        guard let current else { return !required }
        guard current.activityState != .ended, current.activityState != .dismissed else {
            return !required
        }
        let now = Date()
        let firstFrame = started == nil && recorded > 0
        guard firstFrame || silent != noSound || now.timeIntervalSince(lastUpdate) > 60 else { return true }
        if firstFrame { started = now.addingTimeInterval(-recorded) }
        silent = noSound
        lastUpdate = now
        let id = current.id
        Task { [started] in await Self.publish(id: id, started: started, noSound: noSound, now: now) }
        return true
    }

    func end() {
        required = false
        pending = nil
        guard let current else { return }
        self.current = nil
        Self.dismiss(ids: [current.id])
    }

    private nonisolated static func content(started: Date?, noSound: Bool, now: Date) -> ActivityContent<RecordingSession.ContentState> {
        ActivityContent(state: .init(started: started, noSound: noSound), staleDate: now.addingTimeInterval(180))
    }

    private nonisolated static func publish(id: String, started: Date?, noSound: Bool, now: Date) async {
        let session = Session.activities.first { $0.id == id }
        await session?.update(content(started: started, noSound: noSound, now: now), timestamp: now)
    }

    private static func dismiss(ids: [String]) {
        guard !ids.isEmpty else { return }
        let background = UIApplication.shared.beginBackgroundTask(withName: "End recording activity")
        Task {
            await endActivities(ids: ids)
            if background != .invalid { UIApplication.shared.endBackgroundTask(background) }
        }
    }

    private nonisolated static func endActivities(ids: [String]) async {
        for session in Session.activities where ids.contains(session.id) {
            await session.end(nil, dismissalPolicy: .immediate)
        }
    }
}
