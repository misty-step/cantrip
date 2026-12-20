import Combine
import Foundation

// Keep the two permissions independent. A new phone and a new account always
// start with uploads off, even if the old preference file survived a crash.
private struct Permission: Codable {
    let peer: String
    let since: Date
}

@MainActor final class Account: ObservableObject {
    #if os(iOS)
        static let shared = Account(base: .applicationSupportDirectory)
    #endif
    let base: URL
    private var local: LocalLogin { LocalLogin(folder: base.appending(path: "Account")) }
    private var permission: URL { local.folder.appending(path: "share.json") }
    private var pendingCreation: URL { local.folder.appending(path: "creating") }
    private var work: Task<Void, Never>?
    private var poll: Task<Void, Never>?
    private var refreshPending = false
    private var claim: Login?
    private var expiry = Date.distantPast
    private var login: Login?
    @Published var requestedNote: String?
    @Published private(set) var linked = false
    @Published private(set) var paired = false
    @Published private(set) var enrolled = false
    @Published private(set) var since: Date?
    @Published private(set) var peer: String?
    @Published private(set) var scan: Scan?
    @Published private(set) var waiting: String?
    @Published private(set) var keys = Set<String>()
    @Published private(set) var used = 0
    @Published private(set) var notes: [SharedNote] = [] {
        didSet {
            #if os(macOS) && !ACCOUNT_TEST
                MacHooks.publish(notes)
            #endif
        }
    }
    @Published private(set) var downloads = [String: URL]()
    @Published private(set) var busy: String?
    @Published private(set) var problem: String?
    @Published private(set) var lastSync: Date?

    init(base: URL) {
        self.base = base
        enrolled = local.enrolled
        #if DEBUG && targetEnvironment(simulator)
            if CommandLine.arguments.contains("--sample-pair") {
                notes = [SharedNote(id: String(repeating: "a", count: 64), date: Date().addingTimeInterval(-900),
                    audio: [], size: 64044,
                    texts: ["final.txt": "Order the proofs on Thursday.",
                            "raw.txt": "Um, order the proofs on Thursday at the letterpress shop."])]
            }
        #endif
    }

    #if ACCOUNT_TEST
        // Exercise the actual client state machine without touching Keychain.
        func loadFixture(_ fixture: Login) async throws {
            login = fixture
            try await sync()
        }

        func waitForWork() async { await work?.value }
    #endif

    func start() {
        guard enrolled || claim != nil else { return }
        guard work == nil else { refreshPending = true; return }
        refresh()
    }

    func suspend() {
        refreshPending = false
        poll?.cancel()
        #if os(iOS)
            Provider.replaceShared([:])
            keys = []
        #endif
    }
    private func schedule() {
        poll?.cancel()
        guard enrolled || scan != nil else { return }
        let seconds = scan != nil ? 2 : (paired ? 15 : 90)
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
            refresh(automatic: true)
        }
    }

    private func run(_ message: String, _ task: @escaping @MainActor () async throws -> Void) {
        guard work == nil else { return }
        poll?.cancel()
        problem = nil
        busy = message
        work = Task {
            defer {
                busy = nil
                work = nil
                if refreshPending && problem == nil {
                    refreshPending = false
                    start()
                } else {
                    refreshPending = false
                    schedule()
                }
            }
            do { try await task() } catch is CancellationError { return } catch {
                if case LinkFailure.denied = error {
                    clearPeer()
                    linked = false
                }
                problem = (error as? LinkFailure ?? .unavailable).errorDescription
            }
        }
    }

    private func clearPeer() {
        paired = false
        peer = nil
        since = nil
        keys = []
        requestedNote = nil
        notes = []
        downloads = [:]
        lastSync = nil
        #if os(iOS)
            Provider.replaceShared([:])
        #endif
    }

    func pause() {
        if busy == "Sending notes…" {
            do {
                try FileManager.default.removeItem(at: permission)
                since = nil
            } catch { problem = "Couldn’t stop automatic sharing. Try again." }
        }
        work?.cancel()
    }

    func create() {
        run("Creating account…") { [self] in
            guard !local.enrolled, let invite = local.invitation else { throw LinkFailure.invite }
            let owner = Login(id: Seal.digest(invite))
            // Keep the same owner token if the server commits but its response is lost.
            try Data().write(to: pendingCreation, options: .atomic)
            try local.save(owner)
            enrolled = true
            try await sync()
        }
    }

    func refresh(automatic: Bool = false) {
        run(automatic ? "" : "Syncing…") { [self] in
            if scan != nil && expiry < Date() {
                resetScan()
                throw LinkFailure.pairing
            }
            if let claim, let scan {
                let state: Reply
                do { state = try await claim.send("state") } catch LinkFailure.denied { return }  // Awaiting a physical confirmation.
                let root = try scan.seal.decrypt(state.envelope, "join/" + claim.device)
                guard root.count == 32, state.peer == claim.device else { throw LinkFailure.corrupt }
                let phone = Login(id: claim.id, token: claim.token, root: root, owner: false)
                try local.save(phone)
                login = phone
                enrolled = true
                resetScan()
            }
            try await sync()
        }
    }

    private func sync() async throws {
        if login == nil {
            let local = local
            login = try await Task.detached { try local.read() }.value
        }
        guard let login else { return }
        if login.owner && FileManager.default.fileExists(atPath: pendingCreation.path) {
            guard let invite = local.invitation, Seal.digest(invite) == login.id else { throw LinkFailure.invite }
            _ = try await Wire.call(Request(id: login.id, op: "create", tokenHash: login.device), token: invite)
            try FileManager.default.removeItem(at: pendingCreation)
        }
        let state = try await login.send("state")
        linked = true
        paired = state.paired == true
        waiting = state.waiting
        peer = state.peer
        used = state.used ?? 0
        if state.pending != true { resetScan() }
        guard paired else {
            clearPeer()
            return
        }
        let credentials = state.credentials ?? [:]
        #if os(iOS)
            var available = [String: String]()
            for (name, box) in credentials {
                let value = try login.seal.decrypt(box, "key/" + name)
                available[name] = String(data: value, encoding: .utf8)
            }
            guard UIApplication.shared.applicationState == .active else { return }
            Provider.replaceShared(available)
        #endif
        keys = Set(credentials.keys)
        since = nil
        if let peer, let bytes = try? Data(contentsOf: permission),
            let stored = try? JSONDecoder().decode(Permission.self, from: bytes), stored.peer == peer
        {
            since = stored.since
        }
        guard scan == nil else { return }
        let library = LibrarySync(login: login, base: base)
        let incoming = try await library.inbox()
        if notes != incoming { notes = incoming }
        if let since, paired, let peer {
            busy = "Sending notes…"
            try await library.publish(since: since, peer: peer)
            used = try await login.send("state").used ?? used
        }
        lastSync = Date()
    }

    func pair() {
        run("Preparing code…") { [self] in
            guard let login, login.owner else { throw LinkFailure.denied }
            let fresh = Scan(id: login.id)
            _ = try await login.send("pair", hash: Seal.digest(fresh.challenge))
            waiting = nil
            scan = fresh
            expiry = Date().addingTimeInterval(300)
        }
    }

    func join(_ code: String) {
        run("Requesting access…") { [self] in
            guard !enrolled else { throw LinkFailure.denied }
            let qr = try Scan(code: code)
            let phone = Login(id: qr.id, owner: false)
            _ = try await Wire.call(Request(id: qr.id, op: "join", tokenHash: phone.device), token: qr.challenge)
            scan = qr
            expiry = Date().addingTimeInterval(300)
            claim = phone
            waiting = phone.device
        }
    }

    func approve(_ expected: String) {
        run("Pairing…") { [self] in
            guard let login, login.owner, let scan, waiting == expected else { throw LinkFailure.pairing }
            let sealed = try scan.seal.encrypt(login.root, "join/" + expected)
            _ = try await login.send("approve", hash: expected, value: sealed)
            resetScan()
            try await sync()
        }
    }

    func resetScan() {
        scan = nil
        waiting = nil
        claim = nil
    }

    func share(_ name: String, enabled: Bool) {
        #if os(macOS) && !ACCOUNT_TEST
            run(enabled ? "Sharing key…" : "Removing key…") { [self] in
                guard let login, login.owner, paired, let peer, ["Gemini", "OpenRouter"].contains(name) else {
                    throw LinkFailure.unpaired
                }
                var value: Data?
                if enabled {
                    value = try await Task.detached {
                        guard let macKey = MacHooks.current.withLock({ $0?.saved }) else { throw LinkFailure.key }
                        var key = Data(count: 4096)
                        defer { key.resetBytes(in: 0..<key.count) }
                        let count = key.withUnsafeMutableBytes {
                            macKey(name == "Gemini" ? 1 : 2, $0.baseAddress!, $0.count)
                        }
                        guard count > 0 else { throw LinkFailure.key }
                        return try login.seal.encrypt(Data(key.prefix(count)), "key/" + name)
                    }.value
                }
                _ = try await login.send("share", hash: peer, name: name, value: value)
                try await sync()
            }
        #endif
    }

    func upload(since date: Date?) {
        run("Updating sharing…") { [self] in
            guard let peer else { throw LinkFailure.unpaired }
            if let date {
                try JSONEncoder().encode(Permission(peer: peer, since: date)).write(
                    to: permission, options: .atomic)
            } else if FileManager.default.fileExists(atPath: permission.path) {
                try FileManager.default.removeItem(at: permission)
            }
            since = date
            try await sync()
        }
    }

    func download(_ note: SharedNote) {
        run("Downloading WAV…") { [self] in
            guard let login, paired, notes.contains(note) else { throw LinkFailure.denied }
            downloads[note.id] = try await LibrarySync(login: login, base: base).download(note)
        }
    }

    enum Exit { case removePhone, forget, destroy }
    func disconnect(_ action: Exit) {
        run("Disconnecting…") { [self] in
            if action != .forget {
                guard let login else { throw LinkFailure.denied }
                _ = try await login.send(action == .destroy ? "destroy" : "unlink")
            }
            resetScan()
            clearPeer()
            if FileManager.default.fileExists(atPath: permission.path) {
                try FileManager.default.removeItem(at: permission)
            }
            if action == .removePhone, login?.owner == true { return }
            try local.forget()
            enrolled = false
            linked = false
            login = nil
            used = 0
        }
    }
}
#if os(iOS)
    import UIKit
#endif
