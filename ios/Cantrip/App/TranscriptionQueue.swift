import Combine
import Foundation
#if os(iOS)
import UIKit

/// A little time to finish short takes after a Lock Screen stop. Long takes
/// may be suspended. The receipt, not this assertion, guarantees a retry.
@MainActor final class ProcessingTime {
    private var id = UIBackgroundTaskIdentifier.invalid

    init(_ name: String = "Save transcription", expired: @escaping @MainActor () -> Void = {}) {
        id = UIApplication.shared.beginBackgroundTask(withName: name) { [weak self] in
            expired()
            self?.end()
        }
    }

    func end() {
        guard id != .invalid else { return }
        let current = id
        id = .invalid
        UIApplication.shared.endBackgroundTask(current)
    }
}
#endif

/// One on-device recognizer, owned by the app rather than a detail screen.
/// The recording, its capture marker and its raw revisions are authoritative.
@MainActor final class TranscriptionQueue: ObservableObject {
    static let shared = TranscriptionQueue(recognize: LocalSpeech.recognize)
    typealias Recognize = @Sendable (URL) async throws -> String
    typealias Send = @Sendable (Provider, Provider.Input) async throws -> String

    /// Which opening of Cantrip has the keys. Nil while the phone is locked or
    /// the account is still opening its shared keys.
    var session: @MainActor () -> Int? = { 0 }
    /// Starts the edit a person chose for every new recording. False means that
    /// `left` cut it off.
    var clean: @MainActor (Take, _ left: @escaping @MainActor () -> Bool) -> Task<Bool, Never> = { _, _ in Task { true } }

    /// Whether Cantrip is off the screen, where iOS can stop a recognizer.
    var closed: @MainActor () -> Bool = { false }
    /// Something was saved, or nothing more can be done for now.
    var changed: @MainActor () -> Void = {}
    var working: Bool { running || !pending.isEmpty || scans > 0 || edits > 0 }

    @Published private(set) var unsaved: [URL: String] = [:]
    @Published private(set) var revision = 0

    private enum Stage {
        case checking, ready, queued, transcribing, saving, paused
        // The transcript is saved. The chosen edit still has to start.
        case transcribed
        case failed(Problem)
    }

    @Published private var stages: [URL: Stage] = [:]
    // An explicit cloud request lives for one attempt. Relaunch resumes locally,
    // or with the automatic choices this recording finished with.
    private var requests: [URL: Provider] = [:]
    @Published private(set) var notices: [URL: String] = [:]
    // The parts of a long recording that a provider has returned while it waits.
    private var progress: [URL: Provider.Progress] = [:]
    private var pending: [Take] = []
    private var running = false
    private var scans = 0
    private var edits = 0
    private let recognize: Recognize
    private let send: Send

    init(recognize: @escaping Recognize, send: @escaping Send = { try await $0.send($1) }) {
        self.recognize = recognize
        self.send = send
    }

    func status(_ note: Take) -> String? {
        switch stages[note.id] {
        case .checking, .ready, .transcribed, nil: nil
        case .queued: "Waiting to transcribe…"
        case .transcribing: requests[note.id].map { "Transcribing with \($0.rawValue)…" } ?? "Transcribing on this iPhone…"
        case .saving: "Saving transcript…"
        case .paused: "Transcription paused. Reopen Cantrip or retry."
        case .failed(let cause): cause.message
        }
    }

    func isBusy(_ note: Take) -> Bool {
        switch stages[note.id] {
        case .checking, .queued, .transcribing, .saving: true
        default: false
        }
    }

    /// Called at launch and when returning to the foreground. Scan older notes
    /// first. A new request, deletion or stop may supersede the scan.
    func resume(_ notes: [Take]) {
        let unchecked = notes.reversed().filter {
            switch stages[$0.id] {
            case nil, .paused, .transcribed: true
            default: false
            }
        }
        guard !unchecked.isEmpty else { return }
        var checking = stages
        for note in unchecked { checking[note.id] = .checking }
        stages = checking
        scans += 1
        Task {
            let restored = await Task.detached(priority: .utility) {
                unchecked.map { ($0, Receipt.recover($0)) }
            }.value
            var scanned = stages
            for (note, stage) in restored {
                guard case .checking = scanned[note.id] else { continue }
                scanned[note.id] = stage
                if case .queued = stage { pending.append(note) }
            }
            stages = scanned
            for (note, _) in restored {
                if case .transcribed = stages[note.id] { edit(note) }
            }
            scans -= 1
            advance()
            changed()
        }
    }

    /// A completed recording or a user-requested retry. Only an explicit
    /// request can start work on an interrupted recording. Only a recording
    /// that just finished carries the automatic choices.
    func enqueue(_ note: Take, provider: Provider? = nil, automatic: Automatic = Automatic()) {
        guard unsaved[note.id] == nil else { return }
        switch stages[note.id] {
        case .queued, .transcribing, .saving: return
        default: break
        }
        do {
            try Receipt.write(note, failure: nil, automatic: automatic)
            stages[note.id] = .queued
            requests[note.id] = provider
            notices[note.id] = nil
            progress[note.id] = nil
            pending.append(note)
            advance()
        } catch {
            stages[note.id] = .failed(.storage)
        }
    }

    func retrySave(_ note: Take) {
        guard let text = unsaved[note.id], !isBusy(note) else { return }
        stages[note.id] = .saving
        Task {
            let result = await Task.detached { Self.save(text, for: note) }.value
            finish(note, result)
        }
    }

    func forget(_ note: Take) {
        guard !isBusy(note) else { return }
        notices[note.id] = nil
        progress[note.id] = nil
        stages[note.id] = nil
        unsaved[note.id] = nil
    }

    private func advance() {
        guard !running, !pending.isEmpty else { return }
        let note = pending.removeFirst()
        // A request for one note replaces the automatic choices.
        let automatic = requests[note.id] == nil ? Receipt.automatic(note).allowed : Automatic()
        guard !automatic.speech || hasKey(.gemini) else {
            // Opening Cantrip brings the key back and resumes this note.
            stages[note.id] = .paused
            return advance()
        }
        running = true
        if automatic.speech { requests[note.id] = .gemini }
        let provider = requests[note.id]
        let opened = session()
        stages[note.id] = .transcribing
        #if os(iOS)
        let time = ProcessingTime()
        #endif
        Task {
            #if os(iOS)
            defer { time.end() }
            #endif
            let start = progress[note.id] ?? Provider.Progress()
            let result = await Task.detached(priority: .userInitiated) { [recognize, send, left = left(since: opened)] in
                do {
                    let audio = try note.playable()
                    let result = try await Processed.run(provider: provider, left: {
                        guard automatic.speech else { return false }
                        return await left()
                    }) { destination in
                        try await Provider.transcribe(audio, from: start) { part in
                            // Turning the choice off also stops a long recording at its next part.
                            guard !automatic.speech || UserDefaults.standard.bool(forKey: Automatic.speechKey)
                            else { throw Provider.Failure.off }
                            return try await send(destination, part)
                        } sent: { done in
                            await self.keep(done, for: note)
                        }
                    } local: {
                        try await recognize(audio)
                    }
                    let text = result.words
                    guard !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                        throw NoteError.noWords
                    }
                    return Self.save(text, for: note, notice: result.notice)
                } catch is CancellationError {
                    // An interrupted attempt stays pending on disk.
                    return Result.paused
                } catch {
                    // Being cut off says nothing about the recording. Try again.
                    if !(error is NoteError), await self.stopped(since: opened) { return Result.paused }
                    return Result.failed(Receipt.recordFailure(note, Problem(error)))
                }
            }.value
            finish(note, result)
            running = false
            if case .paused = result, returned(since: opened) {
                stages[note.id] = .queued
                pending.insert(note, at: 0)
            }
            advance()
            changed()
        }
    }

    /// False while the phone or a closed app keeps the key away. True without
    /// one, so that a note never waits for a key that doesn't exist.
    private func hasKey(_ provider: Provider) -> Bool {
        (try? provider.key()) != nil || session() != nil
    }

    /// Leaving Cantrip can cut off a request. iOS reports that only after the
    /// person returns, when the keys can already be back.
    private func left(since opened: Int?) -> @MainActor () -> Bool {
        { [session] in session() == nil || session() != opened }
    }

    /// Then nothing else starts the work again.
    private func returned(since opened: Int?) -> Bool {
        session() != nil && session() != opened
    }

    /// iOS suspended Cantrip, or can do so at any time.
    private func stopped(since opened: Int?) -> Bool {
        closed() || session() != opened
    }

    private func keep(_ done: Provider.Progress, for note: Take) {
        progress[note.id] = done
    }

    /// Starts the edit chosen for a new recording. The receipt stays until the
    /// edit ends. If the key is away, the person leaves before the reply or the
    /// app is closed, opening Cantrip starts it again.
    private func edit(_ note: Take) {
        guard Receipt.automatic(note).allowed.clean else {
            try? FileManager.default.removeItem(at: Receipt.url(note))
            stages[note.id] = .ready
            return
        }
        guard hasKey(.router) else { return }
        stages[note.id] = .ready
        let opened = session()
        let work = clean(note, left(since: opened))
        edits += 1
        Task {
            defer {
                edits -= 1
                changed()
            }
            if await !work.value {
                stages[note.id] = .transcribed
                if returned(since: opened) { edit(note) }
            } else if Receipt.automatic(note).clean {
                // Asking for this note again has written a receipt without it.
                try? FileManager.default.removeItem(at: Receipt.url(note))
            }
        }
    }

    private enum Result: Sendable {
        case saved(String?), paused, unsaved(String), failed(Problem)
    }

    private nonisolated static func save(_ text: String, for note: Take, notice: String? = nil) -> Result {
        do {
            try note.save(text)
            // Keep what was heard as its own version. The one on top has the
            // person's spelling.
            let spelled = Vocabulary.current.corrected(text)
            if spelled != text { try? note.save(spelled) }
            return .saved(notice)
        } catch {
            _ = Receipt.recordFailure(note, .save)
            return .unsaved(text)
        }
    }

    private func finish(_ note: Take, _ result: Result) {
        requests[note.id] = nil
        if case .paused = result {} else { progress[note.id] = nil }
        switch result {
        case .paused: stages[note.id] = .paused
        case .failed(let reason): stages[note.id] = .failed(reason)
        case .saved(let notice):
            notices[note.id] = notice
            unsaved[note.id] = nil
            stages[note.id] = .transcribed
            revision += 1
            edit(note)
        case .unsaved(let text):
            unsaved[note.id] = text
            stages[note.id] = .failed(.save)
            revision += 1
        }
    }

    private enum Problem: String, Codable, Sendable {
        case empty, noWords, unavailable, recognition, storage, save

        init(_ error: Error) {
            switch error {
            case NoteError.empty: self = .empty
            case NoteError.noWords: self = .noWords
            case NoteError.unavailable: self = .unavailable
            default: self = .recognition
            }
        }

        var message: String? {
            switch self {
            case .empty: NoteError.empty.errorDescription
            case .noWords: NoteError.noWords.errorDescription
            case .unavailable: NoteError.unavailable.errorDescription
            case .recognition: "Couldn’t transcribe. Check language downloads and try again."
            case .storage: "Couldn’t save transcription status. Check free space and retry."
            case .save: "Transcript not saved. Your audio is still available."
            }
        }
    }

    /// No speech or file paths. A new revision published before termination
    /// satisfies an outstanding request even if its receipt wasn't removed.
    private struct Receipt: Codable, Sendable {
        let previous: String
        let failure: Problem?
        // The choices this recording finished with. Later ones never reach back to it.
        let automatic: Automatic?

        static func url(_ note: Take) -> URL {
            note.folder.appending(path: "transcription.json")
        }

        static func automatic(_ note: Take) -> Automatic {
            let receipt = try? JSONDecoder().decode(Self.self, from: Data(contentsOf: url(note)))
            return receipt?.automatic ?? Automatic()
        }

        static func write(_ note: Take, failure: Problem?, automatic: Automatic = Automatic()) throws {
            let receipt = Receipt(previous: try note.versions().first?.lastPathComponent ?? "", failure: failure,
                                  automatic: automatic == Automatic() ? nil : automatic)
            try JSONEncoder().encode(receipt).write(to: url(note), options: .atomic)
        }

        static func recordFailure(_ note: Take, _ problem: Problem) -> Problem {
            do {
                try write(note, failure: problem)
                return problem
            } catch {
                return .storage
            }
        }

        static func recover(_ note: Take) -> Stage {
            do {
                let latest = try note.versions().first?.lastPathComponent
                if FileManager.default.fileExists(atPath: url(note).path) {
                    let receipt = try JSONDecoder().decode(Self.self, from: Data(contentsOf: url(note)))
                    guard receipt.previous == (latest ?? "") else {
                        return receipt.automatic?.clean == true ? .transcribed : .ready
                    }
                    if let problem = receipt.failure { return .failed(problem) }
                    return .queued
                }
                // Includes termination between publication of 'captured' and enqueue.
                return note.complete && latest == nil ? .queued : .ready
            } catch {
                return .failed(.storage)
            }
        }
    }
}
