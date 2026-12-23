import Observation
import Foundation
#if os(iOS)
    import UIKit
#endif

/// Presents the most recent Rust snapshot. No account secrets, approvals or
/// sharing permissions are persisted by the UI.
@MainActor @Observable final class Account {
    #if os(iOS)
        static let shared = Account(base: .applicationSupportDirectory)
    #endif

    let base: URL
    private var work: Task<Void, Never>?
    private var poll: Task<Void, Never>?
    private var refreshPending = false
    private var suspended = false
    /// Whether shared keys are in memory, or known to be unavailable.
    private(set) var loaded = false
    /// Which opening of Cantrip has them. Nil while they are away.
    var session: Int? { loaded ? departures : nil }
    private var departures = 0
    var requestedNote: String?
    private(set) var enrolled = false
    private(set) var device = ""
    private(set) var devices = [String]()
    private(set) var labels = [String: String]()
    private(set) var send = "off"
    private(set) var code: String?
    private(set) var joining = false
    private(set) var fingerprint: String?
    /// The member that is a sign-in key rather than a device.
    private(set) var signin: String?
    /// A key just created. Shown once and never saved by the app.
    var newKey: String?
    private(set) var keys = Set<String>()
    private(set) var used = 0
    private(set) var limit = 1_000_000_000
    private(set) var notes: [SharedNote] = [] {
        didSet {
            #if os(macOS) && !ACCOUNT_TEST
                MacHooks.publish(notes)
            #endif
        }
    }
    private(set) var downloads = [String: URL]()
    private(set) var busy: String?
    private(set) var problem: String?
    private(set) var lastSync: Date?
    /// The last sync got further, but not to the end.
    private(set) var more = false
    /// Whether Cantrip is off the screen, where nothing may poll.
    var closed: @MainActor () -> Bool = {
        #if os(iOS)
            return UIApplication.shared.applicationState == .background
        #else
            return false
        #endif
    }

    var pairing: Bool { joining || code != nil || fingerprint != nil }
    var paired: Bool { devices.count > 1 }

    init(base: URL) {
        self.base = base
        #if DEBUG && targetEnvironment(simulator)
            if CommandLine.arguments.contains("--sample-pair") {
                notes = [SharedNote(id: String(repeating: "a", count: 64), date: Date().addingTimeInterval(-900),
                    audio: [], size: 64044,
                    texts: ["final.txt": "Order the proofs on Thursday.",
                            "raw.txt": "Um, order the proofs on Thursday at the letterpress shop."])]
            }
        #endif
    }

    func start() {
        // Work that began before the person left can end after it. Then only
        // `open` brings the keys back.
        guard !closed() else { return }
        suspended = false
        guard work == nil else { refreshPending = true; return }
        #if DEBUG && targetEnvironment(simulator)
            if CommandLine.arguments.contains("--sample-pair") { return }
        #endif
        // Read the keys on this device first, so that nothing waits for the network.
        perform(pairing || (!device.isEmpty && !enrolled) ? "status" : enrolled && loaded ? "sync" : "local", message: "")
    }

    func suspend() {
        suspended = true
        departures += 1
        refreshPending = false
        poll?.cancel()
        newKey = nil
        loaded = false
        clearCredentials()
    }

    /// Brings the keys back for a moment while Cantrip is closed, until the
    /// next `suspend`. False if this phone can't read them yet.
    func open() async -> Bool {
        suspended = false
        while let work { await work.value }
        if !loaded {
            perform("local", message: "")
            await work?.value
        }
        return loaded
    }

    /// Sends what is finished here. True once the account has all of it.
    func deliver() async -> Bool {
        while let work { await work.value }
        more = false
        guard !suspended else { return false }
        guard enrolled else { return true }
        let before = await waiting()
        // Nothing goes yet if only words are missing.
        guard before == "ready" else { return before == nil }
        while let work { await work.value }
        guard !suspended else { return false }
        perform("sync", message: "")
        await work?.value
        let after = await waiting()
        // The connection is back, so missing words needn't wait for hours.
        if after == "words" { more = true }
        return after == nil
    }

    /// What the account still lacks from here. Compares only files on this
    /// device, so it needs no connection.
    private func waiting() async -> String? {
        let client = PeerClient(base: base)
        let state = await Task.detached(priority: .utility) { Result { try client.request("unsent") } }.value
        guard case .success(let state) = state else { return "unknown" }
        return state.unsent
    }

    private func clearCredentials() {
        keys = []
        #if os(iOS)
            Provider.replaceShared([:])
        #endif
    }

    private func schedule() {
        poll?.cancel()
        guard !suspended, enrolled || pairing else { return }
        let seconds = pairing ? 2 : 15
        poll = Task { [weak self] in
            do { try await Task.sleep(for: .seconds(seconds)) } catch { return }
            guard let self else { return }
            #if os(iOS)
                guard UIApplication.shared.applicationState == .active else { return }
                if Recorder.shared.recording {
                    schedule()
                    return
                }
            #endif
            start()
        }
    }

    private func apply(_ state: PeerState) {
        if device != state.device {
            requestedNote = nil
            downloads = [:]
            lastSync = nil
        }
        device = state.device
        devices = state.devices
        labels = state.labels
        enrolled = state.enrolled
        used = state.used
        limit = state.limit
        send = state.send
        code = state.code
        joining = state.joining
        fingerprint = state.fingerprint
        signin = state.signin
        if let key = state.key { newKey = key }
        if !enrolled { newKey = nil }
        if notes != state.notes { notes = state.notes }
        guard !suspended else { return }
        #if os(iOS)
            Provider.replaceShared(state.credentials)
        #endif
        keys = Set(state.keys)
        loaded = true
    }

    func perform(_ op: String, _ arg: String = "", message: String) {
        guard work == nil else { return }
        poll?.cancel()
        problem = nil
        busy = message
        let client = PeerClient(base: base)
        work = Task {
            defer {
                busy = nil
                work = nil
                let retry = refreshPending && problem == nil && !suspended
                refreshPending = false
                if retry { start() } else { schedule() }
            }
            do {
                let state = try await Task.detached(priority: .utility) {
                    #if os(iOS)
                        if op == "sync" { return try client.sync(.current) }
                    #endif
                    let key = op == "share" ? try client.savedKey(arg) : nil
                    return try client.request(op, arg, key: key)
                }.value
                let joined = !enrolled && state.enrolled && !state.joining
                apply(state)
                if op == "audio", let path = state.path { downloads[arg] = URL(fileURLWithPath: path) }
                if op == "sync" {
                    lastSync = Date()
                    more = state.more ?? false
                }
                if joined || (op == "local" && !device.isEmpty) || (op == "send" && send != "off") {
                    refreshPending = true
                }
            } catch {
                // On rejection Rust discards the device's vault, so reading it
                // again clears everything here. An outage keeps it all, shared
                // keys included. Drop those if the vault can't be read.
                if op != "local", let local = try? await Task.detached(priority: .utility, operation: {
                    try client.request("local")
                }).value {
                    apply(local)
                } else {
                    clearCredentials()
                }
                // While closed, a vault that can't be read opens later.
                loaded = !suspended && !(op == "local" && closed())
                problem = (error as? PeerError ?? .unavailable).error
            }
        }
    }

    #if ACCOUNT_TEST
        func waitForWork() async {
            while let work { await work.value }
        }
    #endif

    func join(_ code: String) {
        let value = code.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty else { return }
        perform("pair", value, message: "Requesting access…")
    }

    /// Marks a deleted recording, so that the next sync removes its account
    /// copy. This only writes a small file, even while another sync runs.
    func forget(_ folder: String) {
        _ = try? PeerClient(base: base).request("forget", folder)
    }

    func download(_ note: SharedNote) {
        guard notes.contains(note) else { return }
        perform("audio", note.id, message: "Downloading WAV…")
    }
}
