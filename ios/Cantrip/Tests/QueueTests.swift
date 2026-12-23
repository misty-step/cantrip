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
        try await identity(root)
        try await automaticCapture(root)
        try await interruptedRetry(root)
        try await publicationBoundary(root)
        try await pausedAndCorrupt(root)
        try await explicitFailures(root)
        try await newRecordings(root)
        try await saveFailure(root)
        print("PASS automatic transcription, cloud choices for new recordings, FIFO, deduplication, interruption, process death, publication, explicit retry and storage recovery")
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

    /// The choices for new recordings, with a pretend provider and key.
    static func newRecordings(_ root: URL) async throws {
        let settings = UserDefaults.standard
        let names = [Automatic.speechKey, Automatic.cleanKey, Provider.localOnlyKey]
        defer {
            names.forEach(settings.removeObject)
            Provider.replaceShared([:])
        }
        names.forEach(settings.removeObject)
        Provider.replaceShared(["Gemini": "synthetic", "OpenRouter": "synthetic"])
        let cloud = Recognizer()
        var cleaned = [URL]()
        func queue(_ send: @escaping TranscriptionQueue.Send) -> TranscriptionQueue {
            let queue = TranscriptionQueue(recognize: { _ in "On this iPhone" }, send: send)
            queue.clean = { cleaned.append($0.id) }
            return queue
        }
        func result(_ queue: TranscriptionQueue, _ expected: [String], during: () -> Void = {}) async throws -> Take {
            let take = try note(in: root)
            queue.enqueue(take, automatic: .current)
            during()
            try await wait(queue, [take])
            try check(take, expected)
            return take
        }

        // Off, or a key alone, sends nothing.
        let nothing: TranscriptionQueue.Send = { _, _ in fatalError("Nothing may be sent") }
        let never = queue(nothing)
        _ = try await result(never, ["On this iPhone"])
        precondition(cleaned.isEmpty)

        // Text only. The recording itself stays on the phone.
        settings.set(true, forKey: Automatic.cleanKey)
        let edited = try await result(never, ["On this iPhone"])
        precondition(cleaned == [edited.id])

        settings.set(true, forKey: Automatic.speechKey)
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
        precondition(cleaned.count == 2)

        // A failed provider finishes on the phone. The chosen edit still runs.
        let failing = queue { _, _ in throw Provider.Failure.quota }
        let local = try await result(failing, ["On this iPhone"])
        precondition(cleaned.last == local.id && failing.notices[local.id]!.contains("Gemini failed"))

        // On-device only also stops a recording that is already waiting.
        let blocked = queue { _, _ in
            UserDefaults.standard.set(true, forKey: Provider.localOnlyKey)
            return try await cloud.recognize(root)
        }
        let first = try note(in: root)
        let second = try note(in: root)
        for take in [first, second] { blocked.enqueue(take, automatic: .current) }
        try await wait(blocked, [first, second])
        try check(first, ["Synthetic result 2"])
        try check(second, ["On this iPhone"])
        precondition(cleaned.last == local.id)
        settings.removeObject(forKey: Provider.localOnlyKey)

        // Turning the choice off stops a long recording at its next part. The
        // phone transcribes all of it. A request for this one note still goes.
        let parts = Recognizer()
        let long = try note(in: root, seconds: 400)
        let turnedOff = queue { _, _ in
            UserDefaults.standard.set(false, forKey: Automatic.speechKey)
            return try await parts.recognize(root)
        }
        turnedOff.enqueue(long, automatic: .current)
        try await wait(turnedOff, [long])
        try check(long, ["On this iPhone"])
        var sentParts = await parts.calls.count
        precondition(sentParts == 1 && turnedOff.notices[long.id]!.contains("Gemini stopped. You turned off"))
        turnedOff.enqueue(long, provider: .gemini)
        try await wait(turnedOff, [long])
        sentParts = await parts.calls.count
        precondition(sentParts > 3 && turnedOff.notices[long.id] == "Gemini completed this version.")
        settings.set(true, forKey: Automatic.speechKey)

        // Leaving Cantrip while the phone transcribes takes the keys away. The
        // edit starts once they are back, also after a relaunch, and only once.
        let left = TranscriptionQueue(recognize: { _ in fatalError("Sent to Gemini") }, send: { _, _ in
            Provider.replaceShared([:])
            return "Heard"
        })
        left.clean = { _ in fatalError("No key to edit with") }
        left.keysLoaded = { false }
        let waiting = try note(in: root)
        let changed = try note(in: root)
        for take in [waiting, changed] {
            Provider.replaceShared(["Gemini": "synthetic", "OpenRouter": "synthetic"])
            left.enqueue(take, automatic: .current)
            try await wait(left, [take])
            try check(take, ["Heard"])
            precondition(left.status(take) == nil)
        }
        left.resume([waiting, changed])
        try await wait(left, [waiting, changed])
        let count = cleaned.count
        let reopened = queue(nothing)
        // Asking again replaces the choice that was waiting.
        reopened.enqueue(changed)
        Provider.replaceShared(["Gemini": "synthetic", "OpenRouter": "synthetic"])
        for _ in 0..<2 {
            reopened.resume([waiting, changed])
            try await wait(reopened, [waiting, changed])
        }
        let later = queue(nothing)
        later.resume([waiting, changed])
        try await wait(later, [waiting, changed])
        precondition(cleaned.count == count + 1 && cleaned.last == waiting.id)
        try check(waiting, ["Heard"])
        try check(changed, ["On this iPhone", "Heard"])

        // Without keys on a locked phone, wait. Then use the choices from the
        // recording. An older note never joins them.
        settings.set(false, forKey: Automatic.speechKey)
        settings.set(false, forKey: Automatic.cleanKey)
        let older = try note(in: root)
        let stopped = TranscriptionQueue { _ in throw CancellationError() }
        stopped.enqueue(older, automatic: .current)
        try await wait(stopped, [older])
        settings.set(true, forKey: Automatic.speechKey)
        Provider.replaceShared([:])
        on.keysLoaded = { false }
        let locked = try note(in: root)
        on.enqueue(locked, automatic: .current)
        try await wait(on, [locked])
        try check(locked, [])
        precondition(on.status(locked)!.contains("paused"))
        // The keys can also go partway through a long recording.
        let partway = queue { _, _ in throw Provider.Failure.keychain }
        partway.keysLoaded = { false }
        Provider.replaceShared(["Gemini": "synthetic"])
        partway.enqueue(locked, automatic: .current)
        try await wait(partway, [locked])
        try check(locked, [])
        on.keysLoaded = { true }
        on.resume([locked, older])
        try await wait(on, [locked, older])
        try check(locked, ["Synthetic result 3"])
        try check(older, ["On this iPhone"])

        // No key at all must not hold a note back.
        Provider.replaceShared([:])
        let missing = queue { _, _ in throw Provider.Failure.keychain }
        _ = try await result(missing, ["On this iPhone"])
    }

    static func saveFailure(_ root: URL) async throws {
        let take = try note(in: root)
        try take.save("Original")
        let result = String(repeating: "Sample ", count: 500)
        let queue = TranscriptionQueue { _ in result }
        // Limit only this temporary process. Keep space for the small receipt.
        signal(SIGXFSZ, SIG_IGN)
        var original = rlimit()
        precondition(getrlimit(RLIMIT_FSIZE, &original) == 0)
        var limit = rlimit(rlim_cur: 512, rlim_max: original.rlim_max)
        precondition(setrlimit(RLIMIT_FSIZE, &limit) == 0)
        queue.enqueue(take)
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
