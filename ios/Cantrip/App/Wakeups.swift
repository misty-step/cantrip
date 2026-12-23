import BackgroundTasks
import Security
import UIKit

extension Courier {
    static let shared = Courier(account: .shared, phone: Phone(
        closed: { UIApplication.shared.applicationState == .background },
        recording: { Recorder.shared.recording },
        resume: {
            Recorder.shared.reload()
            TranscriptionQueue.shared.resume(Recorder.shared.notes)
        },
        working: { TranscriptionQueue.shared.working },
        hold: { expired in
            let time = ProcessingTime("Send notes", expired: expired)
            return { time.end() }
        },
        wake: { Wakeups.shared.ask(after: $0) },
        rest: { Wakeups.shared.cancel() }
    ))
}

/// Asks iOS to run Cantrip again while a note still has to go. Nothing is asked
/// for once the account has everything, so an idle phone never wakes for it.
@MainActor final class Wakeups: NSObject {
    static let shared = Wakeups()
    // Listed in project.yml too.
    private static let refresh = "io.mistystep.cantrip.mobile.refresh"
    private static let deliver = "io.mistystep.cantrip.mobile.deliver"
    private static let transfers = "io.mistystep.cantrip.mobile.connection"
    private static let service = URL(string: "https://cantrip-sync.mistystep.io/")!

    private var knock: URLSessionTask?
    private var delivered: Courier.Ending?
    private lazy var session: URLSession = {
        let config = URLSessionConfiguration.background(withIdentifier: Self.transfers)
        config.isDiscretionary = false
        config.sessionSendsLaunchEvents = true
        config.urlCache = nil
        config.httpCookieStorage = nil
        config.urlCredentialStorage = nil
        return URLSession(configuration: config, delegate: self, delegateQueue: .main)
    }()

    /// iOS accepts this only while Cantrip launches.
    func register() {
        for name in [Self.refresh, Self.deliver] {
            // `using: .main` makes the assumption below true.
            BGTaskScheduler.shared.register(forTaskWithIdentifier: name, using: .main) { task in
                nonisolated(unsafe) let task = task
                MainActor.assumeIsolated {
                    // iOS may call this on any thread.
                    task.expirationHandler = { @Sendable in
                        Task { @MainActor in Courier.shared.expire() }
                    }
                    Courier.shared.run(lasting: true) { task.setTaskCompleted(success: true) }
                }
            }
        }
    }

    /// iOS launched Cantrip because the connection is back.
    func connected(_ done: @escaping () -> Void) {
        delivered = { done() }
        _ = session
    }

    /// A tiny request that iOS holds until there is a connection. It carries no
    /// name, key or note. Its answer wakes Cantrip. The scheduler is a second
    /// way in, for when iOS takes its time with the first.
    func ask(after seconds: TimeInterval) {
        knock?.cancel()
        let request = session.downloadTask(with: Self.service)
        request.earliestBeginDate = Date(timeIntervalSinceNow: seconds)
        request.countOfBytesClientExpectsToSend = 500
        request.countOfBytesClientExpectsToReceive = 2_000
        request.resume()
        knock = request
        let next = Date(timeIntervalSinceNow: max(seconds, 15 * 60))
        let short = BGAppRefreshTaskRequest(identifier: Self.refresh)
        short.earliestBeginDate = next
        // More time, for a long recording. iOS picks a moment when the phone is idle.
        let long = BGProcessingTaskRequest(identifier: Self.deliver)
        long.earliestBeginDate = next
        long.requiresNetworkConnectivity = true
        for request in [short, long] as [BGTaskRequest] { try? BGTaskScheduler.shared.submit(request) }
    }

    func cancel() {
        knock?.cancel()
        knock = nil
        session.getAllTasks { @Sendable tasks in
            Task { @MainActor [weak self] in
                for task in tasks where task !== self?.knock { task.cancel() }
            }
        }
        for name in [Self.refresh, Self.deliver] { BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: name) }
    }

    /// Keys saved by earlier versions open only while the phone is unlocked. A
    /// note recorded from a locked phone couldn't leave. They still never leave
    /// this phone, and stay closed from a restart until its first unlock.
    nonisolated static func allowLockedKeys() {
        let level = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        for service in services where keepsLocked(service) {
            SecItemUpdate(locked(service), [kSecAttrAccessible: level] as [CFString: Any] as CFDictionary)
            // The account's key was saved with an access control instead.
            guard keepsLocked(service), let access = SecAccessControlCreateWithFlags(nil, level, [], nil) else { continue }
            SecItemUpdate(locked(service), [kSecAttrAccessControl: access] as [CFString: Any] as CFDictionary)
        }
    }

    /// Then a note recorded from a locked phone waits for the next opening.
    nonisolated static var keysStayLocked: Bool { services.contains(where: keepsLocked) }

    nonisolated private static let services = ["io.mistystep.cantrip.account.v2", "io.mistystep.cantrip.mobile.inference"]

    nonisolated private static func locked(_ service: String) -> CFDictionary {
        [kSecClass: kSecClassGenericPassword, kSecAttrService: service,
         kSecAttrAccessible: kSecAttrAccessibleWhenUnlockedThisDeviceOnly] as [CFString: Any] as CFDictionary
    }

    nonisolated private static func keepsLocked(_ service: String) -> Bool {
        SecItemCopyMatching(locked(service), nil) == errSecSuccess
    }
}

extension Wakeups: URLSessionDownloadDelegate {
    nonisolated func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask,
                                didFinishDownloadingTo location: URL) {}

    nonisolated func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        guard (error as? URLError)?.code != .cancelled else { return }
        Task { @MainActor in Courier.shared.run() }
    }

    nonisolated func urlSessionDidFinishEvents(forBackgroundURLSession session: URLSession) {
        Task { @MainActor in
            let done = delivered
            delivered = nil
            Courier.shared.run(then: done)
        }
    }
}

final class PhoneDelegate: NSObject, UIApplicationDelegate {
    func application(_ application: UIApplication,
                     didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
        Wakeups.shared.register()
        // Clear the keys as soon as the person leaves. The courier brings them
        // back only for as long as it has something to do.
        _ = NotificationCenter.default.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: .main
        ) { _ in
            MainActor.assumeIsolated {
                Account.shared.suspend()
                Courier.shared.run()
            }
        }
        return true
    }

    func application(_ application: UIApplication, handleEventsForBackgroundURLSession identifier: String,
                     completionHandler: @escaping () -> Void) {
        Wakeups.shared.connected(completionHandler)
    }
}
