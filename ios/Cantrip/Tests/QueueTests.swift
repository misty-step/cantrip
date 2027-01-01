import AVFAudio
import Darwin
import Foundation

private actor Recognizer {
    private(set) var calls: [URL] = []
    private var active = false

    func recognize(_ url: URL) async throws -> String {
        precondition(!active, "Two recognizers started together")
        active = true
        defer { active = false }
        calls.append(url)
        try await Task.sleep(for: .milliseconds(10))
        return "Synthetic result \(calls.count)"
    }
}

@main @MainActor struct QueueTests {
    // Hold the first press inside microphone preparation while a second arrives.
    // An earlier failure must not make the second press start the microphone.
    static func shortcutPresses() async throws {
        for fail in [false, true] {
            let shortcuts = RecordingShortcuts()
            let (started, begin) = AsyncStream<Void>.makeStream()
            let (ready, release) = AsyncStream<Void>.makeStream()
            var events = [String]()
            let first = Task {
                try await shortcuts.perform {
                    events.append("preparing")
                    begin.finish()
                    for await _ in ready {}
                    if fail { throw NoteError.unavailable }
                    events.append("recording")
                }
            }
            for await _ in started {}
            Task { @MainActor in release.finish() }
            do {
                try await shortcuts.perform { events.append("saved") }
                try await first.value
                precondition(!fail && events == ["preparing", "recording", "saved"])
            } catch NoteError.unavailable {
                _ = await first.result
                precondition(fail && events == ["preparing"])
            }
            try await shortcuts.perform { events.append("next") }
            precondition(events.last == "next")
        }
        print("PASS overlapping recording shortcuts and recovery after a failed start")
    }

    static func main() async throws {
        if CommandLine.arguments.count == 2 {
            // Die while re-transcribing an existing take. No Swift cleanup runs.
            let folder = URL(fileURLWithPath: CommandLine.arguments[1], isDirectory: true)
            let queue = TranscriptionQueue { _ in Darwin._exit(0) }
            queue.enqueue(Take(folder: folder, created: Date()))
            try await Task.sleep(for: .seconds(5))
            fatalError("Recognition never started")
        }

        let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        try await shortcutPresses()
        try await identity(root)
        try await automaticCapture(root)
        try await interruptedRetry(root)
        try await publicationBoundary(root)
        try await pausedAndCorrupt(root)
        try await explicitFailures(root)
        try await suspended(root)
        try await choices(speech: false, clean: false) { try await newRecordings(root) }
        try await choices(speech: true, clean: false) { try await turnedOffPartway(root) }
        try await choices(speech: true, clean: false) { try await lockedPartway(root) }
        try await choices(speech: true, clean: false) { try await cutOff(root) }
        try await choices(speech: true, clean: true) { try await waitingEdit(root) }
        try await saveFailure(root)
        print("PASS automatic transcription, cloud choices for new recordings, leaving partway, FIFO, deduplication, interruption, process death, publication, explicit retry and storage recovery")
    }

    static func identity(_ root: URL) async throws {
        // App support may be reached through two URL aliases on Apple platforms.
        let target = root.appending(path: "Library", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: target, withIntermediateDirectories: false)
        let alias = root.appending(path: "Alias", directoryHint: .isDirectory)
        try FileManager.default.createSymbolicLink(at: alias, withDestinationURL: target)
        let started = try note(in: alias)
        let listed = try Take.list(in: target)
        precondition(listed.count == 1 && started.id == listed[0].id)
        let recognizer = Recognizer()
        let queue = TranscriptionQueue(recognize: recognizer.recognize)
        queue.enqueue(started)
        queue.resume(listed)
        precondition(queue.isBusy(listed[0]))
        queue.enqueue(listed[0])
        try await wait(queue, listed)
        try check(started, ["Synthetic result 1"])
        precondition(queue.revision == 1)
    }

    static func automaticCapture(_ root: URL) async throws {
        let older = try note(in: root)
        let newer = try note(in: root)
        let partial = try note(in: root, complete: false)
        let recognizer = Recognizer()
        let queue = TranscriptionQueue(recognize: recognizer.recognize)
        let notes = [partial, newer, older]
        queue.resume(notes)
        queue.resume(notes)
        try await wait(queue, notes)
        let firstCalls = await recognizer.calls
        precondition(firstCalls == [older.audio, newer.audio])
        precondition(queue.status(older) == nil && queue.revision == 2)
        try check(older, ["Synthetic result 1"])
        try check(newer, ["Synthetic result 2"])
        try check(partial, [])

        queue.enqueue(partial)
        queue.enqueue(partial)
        queue.resume(notes)
        precondition(queue.isBusy(partial))
        try await wait(queue, notes)
        try check(partial, ["Synthetic result 3"])
        precondition(!partial.complete)
    }

    static func interruptedRetry(_ root: URL) async throws {
        let take = try note(in: root)
        try take.save("Previous")
        let child = Process()
        child.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
        child.arguments = [take.folder.path]
        try child.run()
        child.waitUntilExit()
        precondition(child.terminationStatus == 0)
        let queue = TranscriptionQueue { _ in "Recovered" }
        queue.resume([take])
        try await wait(queue, [take])
        try check(take, ["Recovered", "Previous"])
        precondition(queue.status(take) == nil && queue.revision == 1)
    }

    static func publicationBoundary(_ root: URL) async throws {
        let take = try note(in: root)
        let paused = TranscriptionQueue { _ in throw CancellationError() }
        paused.enqueue(take)
        try await wait(paused, [take])
        precondition(paused.status(take) != nil)
        // The OS can stop the app between the atomic transcript rename and
        // removal of the request file. Relaunch must not duplicate the result.
        try take.save("Committed")
        let queue = TranscriptionQueue { _ in fatalError("Duplicate recognition") }
        queue.resume([take])
        try await wait(queue, [take])
        try check(take, ["Committed"])
        precondition(queue.status(take) == nil)
    }

    static func pausedAndCorrupt(_ root: URL) async throws {
        let paused = try note(in: root)
        let corrupt = try note(in: root, complete: false)
        try Data("{}".utf8).write(to: corrupt.folder.appending(path: "transcription.json"))
        let recognizer = Recognizer()
        let queue = TranscriptionQueue { url in
            if await recognizer.calls.isEmpty {
                _ = try await recognizer.recognize(url)
                throw CancellationError()
            }
            return try await recognizer.recognize(url)
        }
        queue.enqueue(paused)
        try await wait(queue, [paused])
        try check(paused, [])
        queue.resume([paused, corrupt])
        try await wait(queue, [paused, corrupt])
        try check(paused, ["Synthetic result 2"])
        try check(corrupt, [])
        precondition(queue.status(corrupt) != nil && queue.status(paused) == nil)
    }

    static func explicitFailures(_ root: URL) async throws {
        let unavailable = try note(in: root)
        let silent = try note(in: root)
        let error = TranscriptionQueue { url in
            if url == unavailable.audio { throw NoteError.unavailable }
            return "   "
        }
        error.enqueue(unavailable)
        error.enqueue(silent)
        try await wait(error, [unavailable, silent])
        let recognizer = Recognizer()
        let resumed = TranscriptionQueue(recognize: recognizer.recognize)
        resumed.resume([unavailable, silent])
        try await wait(resumed, [unavailable, silent])
        let calls = await recognizer.calls
        precondition(calls.isEmpty)
        precondition(resumed.status(unavailable) == NoteError.unavailable.errorDescription)
        precondition(resumed.status(silent) == NoteError.noWords.errorDescription)
        resumed.enqueue(unavailable)
        try await wait(resumed, [unavailable])
        try check(unavailable, ["Synthetic result 1"])
        resumed.forget(silent)
        precondition(resumed.status(silent) == nil)
    }

    /// iOS can stop the recognizer when it suspends Cantrip. Then the recording
    /// tries again. On an open screen the same error asks the person.
    static func suspended(_ root: URL) async throws {
        let recognizer = Recognizer()
        let queue = TranscriptionQueue { url in
            let words = try await recognizer.recognize(url)
            if await recognizer.calls.count <= 2 { throw CocoaError(.fileReadUnknown) }
            return words
        }
        var changes = 0
        queue.changed = { changes += 1 }
        queue.closed = { true }
        let take = try note(in: root)
        queue.enqueue(take)
        precondition(queue.working)
        try await wait(queue, [take])
        precondition(queue.status(take)!.contains("paused") && !queue.working && changes == 1)
        queue.closed = { false }
        queue.resume([take])
        precondition(queue.working)
        try await wait(queue, [take])
        precondition(queue.status(take)!.contains("Couldn’t transcribe") && !queue.working && changes == 3)
        queue.enqueue(take)
        try await wait(queue, [take])
        try check(take, ["Synthetic result 3"])
        // A silent recording is finished, wherever Cantrip is.
        let silent = TranscriptionQueue { _ in " " }
        silent.closed = { true }
        let quiet = try note(in: root)
        silent.enqueue(quiet)
        try await wait(silent, [quiet])
        precondition(silent.status(quiet) == NoteError.noWords.errorDescription)
        // The account looks for this word before it sends sound without text.
        let receipt = try String(contentsOf: quiet.folder.appending(path: "transcription.json"), encoding: .utf8)
        precondition(receipt.contains("\"failure\":\"noWords\""))
    }

    nonisolated static let keys = ["Gemini": "synthetic", "OpenRouter": "synthetic"]

    /// Keeps the choices in memory. Stored ones are shared by every run of this
    /// program on one Mac.
    nonisolated static func choose(speech: Bool = false, clean: Bool = false, local: Bool = false) {
        UserDefaults.standard.register(defaults: [Automatic.speechKey: speech, Automatic.cleanKey: clean,
                                                  Provider.localOnlyKey: local])
    }

    /// Runs a test with these choices and pretend keys, then removes them.
    static func choices(speech: Bool, clean: Bool, _ test: () async throws -> Void) async throws {
        defer {
            choose()
            Provider.replaceShared([:])
        }
        choose(speech: speech, clean: clean)
        Provider.replaceShared(keys)
        try await test()
    }

    /// The choices for new recordings, with a pretend provider and key.
    static func newRecordings(_ root: URL) async throws {
        let cloud = Recognizer()
        var cleaned = [URL]()
        func queue(_ send: @escaping TranscriptionQueue.Send) -> TranscriptionQueue {
            let queue = TranscriptionQueue(recognize: { _ in "On this iPhone" }, send: send)
            queue.clean = { note, _ in cleaned.append(note.id); return Task { true } }
            return queue
        }
        func result(_ queue: TranscriptionQueue, _ expected: [String]) async throws -> Take {
            let take = try note(in: root)
            queue.enqueue(take, automatic: .current)
            try await wait(queue, [take])
            try check(take, expected)
            return take
        }

        // Off, or a key alone, sends nothing.
        let never = queue { _, _ in fatalError("Nothing may be sent") }
        _ = try await result(never, ["On this iPhone"])
        precondition(cleaned.isEmpty)

        // Text only. The recording itself stays on the phone.
        choose(clean: true)
        let edited = try await result(never, ["On this iPhone"])
        precondition(cleaned == [edited.id])

        choose(speech: true, clean: true)
        let on = queue { provider, _ in
            precondition(provider == .gemini)
            return try await cloud.recognize(root)
        }
        let sent = try await result(on, ["Synthetic result 1"])
        precondition(cleaned == [edited.id, sent.id] && on.notices[sent.id]!.contains("Gemini"))
        // Asking for one note again uses the phone and starts no edit.
        on.enqueue(sent)
        try await wait(on, [sent])
        try check(sent, ["On this iPhone", "Synthetic result 1"])
        // One confirmed request is one attempt. It starts no edit, never waits
        // for a key and isn't sent again after an interruption.
        let asked = queue { _, _ in "Asked once" }
        asked.enqueue(sent, provider: .gemini)
        try await wait(asked, [sent])
        try check(sent, ["Asked once", "On this iPhone", "Synthetic result 1"])
        for (cause, now) in [(Provider.Failure.keychain, ["On this iPhone"]), (CancellationError(), [])] as [(any Error, [String])] {
            let failed = queue { _, _ in throw cause }
            failed.session = { nil }
            let once = try note(in: root)
            failed.enqueue(once, provider: .gemini)
            try await wait(failed, [once])
            try check(once, now)
            never.resume([once])
            try await wait(never, [once])
            try check(once, ["On this iPhone"])
        }
        precondition(cleaned.count == 2)

        // A failed provider finishes on the phone. The chosen edit still runs.
        let failing = queue { _, _ in throw Provider.Failure.quota }
        let local = try await result(failing, ["On this iPhone"])
        precondition(cleaned.last == local.id && failing.notices[local.id]!.contains("Gemini failed"))

        // On-device only also stops a recording that is already waiting.
        let blocked = queue { _, _ in
            choose(speech: true, clean: true, local: true)
            return try await cloud.recognize(root)
        }
        let first = try note(in: root)
        let second = try note(in: root)
        for take in [first, second] { blocked.enqueue(take, automatic: .current) }
        try await wait(blocked, [first, second])
        try check(first, ["Synthetic result 2"])
        try check(second, ["On this iPhone"])
        precondition(cleaned.last == local.id)

        // Without keys on a locked phone, wait. Then use the choices from the
        // recording. An older note never joins them.
        choose()
        let older = try note(in: root)
        let stopped = TranscriptionQueue { _ in throw CancellationError() }
        stopped.enqueue(older, automatic: .current)
        try await wait(stopped, [older])
        choose(speech: true, clean: true)
        Provider.replaceShared([:])
        on.session = { nil }
        let locked = try note(in: root)
        on.enqueue(locked, automatic: .current)
        try await wait(on, [locked])
        try check(locked, [])
        precondition(on.status(locked)!.contains("paused"))
        // Notes without choices never join it, wait for keys or wait behind it:
        // one restored from Files and one left pending by an earlier version.
        let restored = try note(in: root)
        let pending = try note(in: root)
        try Data(#"{"previous":""}"#.utf8).write(to: pending.folder.appending(path: "transcription.json"))
        on.resume([pending, restored, locked])
        try await wait(on, [pending, restored, locked])
        for take in [pending, restored] { try check(take, ["On this iPhone"]) }
        try check(locked, [])
        // Turning the choices off releases a waiting recording to the phone.
        let released = try note(in: root)
        on.enqueue(released, automatic: .current)
        try await wait(on, [released])
        try check(released, [])
        choose()
        on.resume([released])
        try await wait(on, [released])
        try check(released, ["On this iPhone"])
        precondition(cleaned.last == local.id)
        choose(speech: true)
        // The keys can also go partway through a long recording.
        let partway = queue { _, _ in throw Provider.Failure.keychain }
        partway.session = { nil }
        Provider.replaceShared(["Gemini": "synthetic"])
        partway.enqueue(locked, automatic: .current)
        try await wait(partway, [locked])
        try check(locked, [])
        on.session = { 1 }
        on.resume([locked, older])
        try await wait(on, [locked, older])
        try check(locked, ["Synthetic result 3"])
        try check(older, ["On this iPhone"])

        // No key at all must not hold a note back.
        Provider.replaceShared([:])
        let missing = queue { _, _ in throw Provider.Failure.keychain }
        _ = try await result(missing, ["On this iPhone"])
    }

    /// Turning the choice off stops a long recording at its next part, and the
    /// phone transcribes all of it. A request for this one note still goes.
    static func turnedOffPartway(_ root: URL) async throws {
        let parts = Recognizer()
        let long = try note(in: root, seconds: 400)
        let queue = TranscriptionQueue(recognize: { _ in "On this iPhone" }, send: { _, _ in
            choose()
            return try await parts.recognize(root)
        })
        queue.enqueue(long, automatic: .current)
        try await wait(queue, [long])
        try check(long, ["On this iPhone"])
        let sent = await parts.calls.count
        precondition(sent == 1 && queue.notices[long.id]!.contains("Gemini stopped. You turned off"))
        queue.enqueue(long, provider: .gemini)
        try await wait(queue, [long])
        let requested = await parts.calls.count - sent
        precondition(requested > 2 && queue.notices[long.id] == "Gemini completed this version.")
    }

    /// Locking the phone takes the keys away. A long recording goes on from its
    /// last finished part when they are back, and no part is sent twice.
    static func lockedPartway(_ root: URL) async throws {
        let long = try note(in: root, seconds: 900)
        let whole = Recognizer()
        _ = try await Provider.transcribe(long.audio) { @Sendable _ in try await whole.recognize(root) }
        let expected = await whole.calls.count
        let parts = Recognizer()
        let queue = TranscriptionQueue(recognize: { _ in fatalError("Gemini can finish this") }, send: { provider, _ in
            _ = try provider.key()
            let words = try await parts.recognize(root)
            // The phone locks while every second part is on its way.
            if await parts.calls.count % 2 == 0 { Provider.replaceShared([:]) }
            return words
        })
        queue.session = { (try? Provider.gemini.key()) == nil ? nil : 0 }
        queue.enqueue(long, automatic: .current)
        try await wait(queue, [long])
        precondition(queue.status(long)!.contains("paused"))
        for _ in 0..<expected where queue.status(long) != nil {
            Provider.replaceShared(keys)
            queue.resume([long])
            try await wait(queue, [long])
        }
        let sent = await parts.calls.count
        precondition(expected > 4 && sent == expected)
        try check(long, [(1...expected).map { "Synthetic result \($0)" }.joined(separator: "\n")])
    }

    /// iOS cuts off a request when it suspends Cantrip and reports it after the
    /// person returns. The recording goes again, whether its keys are back by
    /// then or not. If nobody left, the phone finishes it.
    static func cutOff(_ root: URL) async throws {
        for (back, words) in [(nil, "Synthetic result 2"), (1, "Synthetic result 2"), (0, "On this iPhone")] {
            let take = try note(in: root)
            let parts = Recognizer()
            let opening = Opening()
            let queue = TranscriptionQueue(recognize: { _ in "On this iPhone" }, send: { _, _ in
                let words = try await parts.recognize(root)
                if await parts.calls.count == 1 {
                    await opening.become(back)
                    throw URLError(.networkConnectionLost)
                }
                return words
            })
            queue.session = { opening.number }
            queue.enqueue(take, automatic: .current)
            try await wait(queue, [take])
            if back == nil {
                try check(take, [])
                opening.become(1)
                queue.resume([take])
                try await wait(queue, [take])
            }
            try check(take, [words])
        }
    }

    /// Which opening of Cantrip has the keys.
    @MainActor final class Opening {
        private(set) var number: Int? = 0
        func become(_ number: Int?) { self.number = number }
    }

    /// The chosen edit waits for its key. It starts again if the person leaves
    /// before the reply or the app is closed, and never after it has ended.
    static func waitingEdit(_ root: URL) async throws {
        var edits = [URL]()
        func queue(_ edit: @escaping @Sendable () async -> Bool) -> TranscriptionQueue {
            let queue = TranscriptionQueue(recognize: { _ in "On this iPhone" }, send: { _, _ in
                // The person leaves while Gemini works.
                Provider.replaceShared([:])
                return "Gemini"
            })
            queue.session = { nil }
            queue.clean = { note, _ in edits.append(note.id); return Task { await edit() } }
            return queue
        }
        func open(_ queue: TranscriptionQueue, _ notes: [Take]) async throws {
            Provider.replaceShared(keys)
            queue.resume(notes)
            try await wait(queue, notes)
            try await Task.sleep(for: .milliseconds(20))
        }

        let ends = queue { true }
        let take = try note(in: root)
        let replaced = try note(in: root)
        for note in [take, replaced] {
            Provider.replaceShared(keys)
            ends.enqueue(note, automatic: .current)
            try await wait(ends, [note])
            try check(note, ["Gemini"])
            // The transcript is there, so nothing says that it is paused.
            precondition(edits.isEmpty && ends.status(note) == nil)
        }
        // Asking for a note again replaces the edit that was waiting.
        ends.enqueue(replaced)
        try await wait(ends, [replaced])
        try check(replaced, ["On this iPhone", "Gemini"])

        let leaves = queue { false }
        for _ in 0..<2 { try await open(leaves, [take, replaced]) }
        let closes = queue { try? await Task.sleep(for: .seconds(60)); return true }
        for _ in 0..<2 { try await open(closes, [take, replaced]) }
        precondition(edits == [take.id, take.id, take.id])
        for _ in 0..<2 { try await open(ends, [take, replaced]) }
        try await open(queue { fatalError("Already edited") }, [take, replaced])
        precondition(edits.count == 4)
        try check(take, ["Gemini"])

        // The phone needs no key to transcribe. Only the edit waits for one.
        choose(clean: true)
        Provider.replaceShared([:])
        let here = try note(in: root)
        ends.enqueue(here, automatic: .current)
        try await wait(ends, [here])
        try check(here, ["On this iPhone"])
        precondition(edits.count == 4)
        try await open(ends, [here])
        precondition(edits.count == 5 && edits.last == here.id)

        // They can also be back before iOS reports that it cut off the edit.
        let opening = Opening()
        let returns = TranscriptionQueue { _ in "On this iPhone" }
        returns.session = { opening.number }
        returns.clean = { note, left in
            edits.append(note.id)
            precondition(!left())
            if edits.count == 6 { opening.become(1) }
            return Task { !left() }
        }
        let quick = try note(in: root)
        returns.enqueue(quick, automatic: .current)
        try await wait(returns, [quick])
        try await Task.sleep(for: .milliseconds(20))
        precondition(edits.count == 7 && edits.last == quick.id)
    }

    static func saveFailure(_ root: URL) async throws {
        let take = try note(in: root)
        try take.save("Original")
        let result = String(repeating: "Sample ", count: 500)
        let queue = TranscriptionQueue { _ in result }
        // Nothing was saved, so there is nothing to edit.
        choose(clean: true)
        defer { choose() }
        queue.clean = { _, _ in fatalError("Edited a transcript that wasn’t saved") }
        // Limit only this temporary process. Keep space for the small receipt.
        signal(SIGXFSZ, SIG_IGN)
        var original = rlimit()
        precondition(getrlimit(RLIMIT_FSIZE, &original) == 0)
        var limit = rlimit(rlim_cur: 512, rlim_max: original.rlim_max)
        precondition(setrlimit(RLIMIT_FSIZE, &limit) == 0)
        queue.enqueue(take, automatic: .current)
        try await wait(queue, [take])
        precondition(setrlimit(RLIMIT_FSIZE, &original) == 0)
        precondition(queue.unsaved[take.id] == result)
        try check(take, ["Original"])
        queue.enqueue(take)
        precondition(!queue.isBusy(take))
        queue.retrySave(take)
        queue.retrySave(take)
        try await wait(queue, [take])
        try check(take, [result, "Original"])
        precondition(queue.unsaved[take.id] == nil && queue.status(take) == nil)
    }

    static func note(in root: URL, complete: Bool = true, seconds: Int = 1) throws -> Take {
        let take = try Take.start(in: root)
        let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16_000,
                                   channels: 1, interleaved: true)!
        let file = try AVAudioFile(forWriting: take.audio, settings: format.settings,
                                   commonFormat: .pcmFormatInt16, interleaved: true)
        let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 16_000)!
        buffer.frameLength = 16_000
        memset(buffer.int16ChannelData![0], 0, 32_000)
        for _ in 0..<seconds { try file.write(from: buffer) }
        file.close()
        if complete { try take.finish(recorded: Double(seconds)) }
        return take
    }

    static func check(_ note: Take, _ expected: [String]) throws {
        let texts = try note.versions().map { try String(contentsOf: $0, encoding: .utf8) }
        precondition(texts == expected)
    }

    static func wait(_ queue: TranscriptionQueue, _ notes: [Take]) async throws {
        let deadline = ContinuousClock.now + .seconds(5)
        while notes.contains(where: queue.isBusy) {
            precondition(ContinuousClock.now < deadline, "Queue stalled")
            try await Task.sleep(for: .milliseconds(5))
        }
    }
}
