import Foundation

/// Takes finished notes to the account while Cantrip is closed. iOS gives it a
/// short time after a recording and can stop it at any point, so every step can
/// be repeated: a note keeps its name, and sending it again replaces it.
@MainActor final class Courier {
    typealias Ending = @MainActor () -> Void

    /// What it needs from the phone. Tests pretend to be one.
    struct Phone {
        var closed: @MainActor () -> Bool
        var recording: @MainActor () -> Bool
        /// Picks up transcripts and edits that were cut off.
        var resume: @MainActor () -> Void
        var working: @MainActor () -> Bool
        /// Keeps Cantrip awake until the returned call. iOS can end it first.
        var hold: @MainActor (_ expired: @escaping @MainActor () -> Void) -> Ending
        /// Asks iOS to run Cantrip again, with a connection, after this many seconds.
        var wake: @MainActor (TimeInterval) -> Void
        var rest: @MainActor () -> Void
    }

    private let account: Account
    private let phone: Phone
    private let settings: UserDefaults
    private static let triesKey = "courier.tries"
    private var turn: Task<Void, Never>?
    private var again = false
    private var expired = false
    private var lasting = false
    private var changes = 0
    private var waiting: CheckedContinuation<Void, Never>?
    private var endings = [Ending]()

    init(account: Account, phone: Phone, settings: UserDefaults = .standard) {
        self.account = account
        self.phone = phone
        self.settings = settings
    }

    /// Called when the person leaves, a recording ends, a connection is back or
    /// iOS has time. `then` tells iOS that this is over. With `lasting`, iOS says
    /// itself when its time is up, which can be minutes instead of seconds.
    func run(lasting: Bool = false, then: Ending? = nil) {
        guard phone.closed() else { then?(); return }
        if let then { endings.append(then) }
        if lasting {
            self.lasting = true
        } else if turn == nil || expired {
            endings.append(phone.hold { [weak self] in
                if self?.lasting == false { self?.expire() }
            })
        }
        expired = false
        again = true
        proceed()
        guard turn == nil else { return }
        turn = Task {
            var left: Bool?
            while again {
                again = false
                left = await pass() ?? left
            }
            turn = nil
            finish(left)
        }
    }

    /// A transcript or an edit was saved, or the queue has nothing more to do.
    func changed() {
        changes += 1
        proceed()
    }

    /// Opening Cantrip sends everything by itself. What iOS was asked for stays
    /// until a look finds nothing left.
    func opened() { if asked { settings.set(0, forKey: Self.triesKey) } }

    private var asked: Bool { settings.object(forKey: Self.triesKey) != nil }

    /// Whether something still has to go. Nil if nobody looked.
    private func pass() async -> Bool? {
        // The end of the recording starts this again.
        guard !phone.recording() else { return nil }
        guard await account.open() else { return true }
        phone.resume()
        while true {
            let seen = changes
            let left = await !account.deliver()
            guard !again, !expired, phone.closed(), phone.working() || changes != seen else { return left }
            if changes == seen { await withCheckedContinuation { waiting = $0 } }
        }
    }

    private func proceed() {
        waiting?.resume()
        waiting = nil
    }

    private func finish(_ left: Bool?) {
        if phone.closed() {
            account.suspend()
            // When the time was up, it asked already.
            if left == false { rest() } else if left == true, !expired { askAgain() }
        }
        end()
    }

    /// iOS suspends Cantrip next. Whatever is under way goes on or starts again
    /// when it wakes.
    func expire() {
        guard !expired, turn != nil else { return }
        expired = true
        if phone.closed() {
            account.suspend()
            askAgain()
        }
        proceed()
        end()
    }

    private func end() {
        let endings = endings
        self.endings = []
        lasting = false
        for ending in endings { ending() }
    }

    /// Soon at first, and right away while an upload moves. Later only a few
    /// times a day, so that a full account or a long outage costs no battery.
    private func askAgain() {
        let tries = account.more ? 0 : settings.integer(forKey: Self.triesKey)
        settings.set(tries + 1, forKey: Self.triesKey)
        let minutes = [0.0, 1, 5, 15, 60, 240]
        phone.wake(minutes[min(tries, minutes.count - 1)] * 60)
    }

    private func rest() {
        guard asked else { return }
        settings.removeObject(forKey: Self.triesKey)
        phone.rest()
    }
}
