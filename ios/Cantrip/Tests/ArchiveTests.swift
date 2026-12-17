import AVFAudio
import Darwin
import Foundation

/// Run from check.sh on macOS. Uses real, private temporary files, no mic.
@main struct ArchiveTests {
    private static func child(_ action: String, folder: URL) throws {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: CommandLine.arguments[0])
        process.arguments = [action, folder.path]
        try process.run()
        process.waitUntilExit()
        precondition(process.terminationStatus == 0)
    }

    static func main() throws {
        if CommandLine.arguments.count == 3 {
            let folder = URL(fileURLWithPath: CommandLine.arguments[2], isDirectory: true)
            if CommandLine.arguments[1] == "interruption" {
                try interruptedCapture(in: folder)
            } else if CommandLine.arguments[1] == "native-wav" {
                try interruptedAppleWriter(in: folder)
            } else {
                // Fail writes in this child only. Never fill the host's disk.
                signal(SIGXFSZ, SIG_IGN)
                var limit = rlimit(rlim_cur: 1, rlim_max: 1)
                precondition(setrlimit(RLIMIT_FSIZE, &limit) == 0)
                let note = Take(folder: folder, created: Date())
                do {
                    try note.save("Transcript beyond the write limit")
                    fatalError("Write to capped file succeeded")
                } catch {}
            }
            return
        }
        let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        try FileManager.default.createDirectory(at: root, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: root) }
        try child("interruption", folder: root)
        let entries = try Take.list(in: root)
        precondition(entries.count == 1 && !entries[0].complete)
        let take = entries[0]
        let recovery = try entries[0].playable()
        let frames = try AVAudioFile(forReading: recovery).length
        precondition(recovery != take.audio && frames == 45 * 60 * 16_000 + 1)
        let file = try FileHandle(forReadingFrom: recovery)
        let size = try file.seekToEnd()
        try file.seek(toOffset: size - 2)
        let tail = try file.readToEnd()
        precondition(tail == Data([0x20, 0x11]))
        let original = try FileHandle(forReadingFrom: take.audio)
        let originalHead = try original.read(upToCount: 44)
        let originalSize = try original.seekToEnd()
        precondition(originalHead == header() && originalSize == size + 1)

        let complete = try Take.start(in: root)
        try FileManager.default.copyItem(at: recovery, to: complete.audio)
        do {
            try complete.finish(recorded: 45 * 60 + 1)
            fatalError("Marked a short recording complete")
        } catch NoteError.incomplete {}
        precondition(!complete.complete)
        try complete.finish(recorded: 45 * 60)
        precondition(complete.complete)
        try complete.save("One")
        do {
            try complete.save(" \n")
            fatalError("Accepted empty transcript")
        } catch NoteError.noWords {}
        try child("write-limit", folder: complete.folder)
        let surviving = try complete.versions().map { try String(contentsOf: $0, encoding: .utf8) }
        precondition(surviving == ["One"])
        let files = try FileManager.default.contentsOfDirectory(atPath: complete.folder.path)
        precondition(!files.contains { $0.hasPrefix(".transcript-") })
        try complete.save("Two")
        let text = try complete.versions().map { try String(contentsOf: $0, encoding: .utf8) }
        precondition(text == ["Two", "One"])
        let restored = try Take.list(in: root)
        precondition(restored.count == 2 && restored.filter(\.complete).count == 1)

        // Also exercise Apple's real chunk layout and unfinalized WAV header.
        let native = root.appending(path: "native", directoryHint: .isDirectory)
        try child("native-wav", folder: native)
        let session = try Take.list(in: native)
        precondition(session.count == 1 && !session[0].complete)
        let source = try session[0].playable()
        let result = try AVAudioFile(forReading: source)
        precondition(result.length == 10 * 16_000)

        // Same file, two timing sources. Import requires exact frames.
        // A confirmed writer can account for up to ONE actual session buffer.
        func example() throws -> Take {
            let take = try Take.start(in: root)
            let wav = try AVAudioFile(forWriting: take.audio, settings: [
                AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 16_000,
                AVNumberOfChannelsKey: 1, AVLinearPCMBitDepthKey: 16,
            ])
            let audio = AVAudioPCMBuffer(pcmFormat: wav.processingFormat, frameCapacity: 16_000)!
            audio.frameLength = 16_000
            for _ in 0..<33 { try wav.write(from: audio) }
            wav.close()
            return take
        }
        for events in [[RecordingStop.confirmed, .storageFailed], [.storageFailed, .confirmed],
                       [.unconfirmed, .storageFailed], [.interrupted, .storageFailed, .confirmed]] {
            var end = RecordingEnd()
            for event in events { end.receive(event) }
            precondition(end.result == .storageFailed)
        }
        var failed = RecordingEnd()
        failed.receive(.encoderFailed)
        failed.receive(.confirmed)
        precondition(failed.result == .encoderFailed)
        var stopped = RecordingEnd()
        stopped.receive(.confirmed)
        stopped.receive(.interrupted)
        precondition(stopped.result == .confirmed)
        let clock = try example()
        do {
            try clock.finish(recorded: 33.005)
            fatalError("An import accepted a short file")
        } catch NoteError.incomplete {}
        precondition(clock.finalize(.confirmed, recorded: 33.005, buffer: 0.01) == nil && clock.complete)
        for (stop, expected) in [(RecordingStop.interrupted, RecordingIssue.interrupted),
                                 (.unconfirmed, .unconfirmed), (.encoderFailed, .encoder), (.storageFailed, .storage)] {
            let note = try example()
            precondition(note.finalize(stop, recorded: 33, buffer: 0.01) == expected)
            precondition(!note.complete && note.warning == expected.message)
        }
        for (time, buffer) in [(33.03, 0.01), (33.1, 1), (34, 0.01)] {
            let clipped = try example()
            precondition(clipped.finalize(.confirmed, recorded: time, buffer: buffer) == .short)
            precondition(!clipped.complete)
        }
        let empty = try Take.start(in: root)
        precondition(empty.finalize(.confirmed, recorded: 33, buffer: 0.01) == .verification && !empty.complete)
        let blocked = try example()
        try FileManager.default.createDirectory(at: blocked.folder.appending(path: "captured"), withIntermediateDirectories: false)
        precondition(blocked.finalize(.confirmed, recorded: 33, buffer: 0.01) == .verification)
        precondition(!blocked.complete)
        let quiet = InputWatch.level(average: -56, peak: -44)
        let soft = InputWatch.level(average: -39, peak: -28)
        let loud = InputWatch.level(average: -15, peak: -7)
        precondition(quiet < 0.1 && soft > quiet && loud > soft && loud <= 1)
        precondition(InputWatch.level(average: .nan, peak: -10) == 0)
        precondition(InputWatch.level(average: -65, peak: -63) == 0)
        print("PASS 33 s writer confirmation, strict import, interruption, clock limits, marker failure, speech levels")

        var watch = InputWatch()
        precondition(!watch.observe(elapsed: 0.5, recorded: 0.5, peakDB: -100))
        precondition(watch.observe(elapsed: 2, recorded: 2, peakDB: -100))
        precondition(!watch.observe(elapsed: 3, recorded: 3, peakDB: -25))
        precondition(watch.observe(elapsed: 5, recorded: 3, peakDB: -25))

        let now = Date()
        try Transfer.offer("First", in: root, now: now)
        let stale = Transfer.pending(in: root, now: now)!.id
        try Transfer.offer("Second", in: root, now: now)
        precondition(Transfer.claim(stale, in: root, now: now) == nil)
        let chosen = Transfer.pending(in: root, now: now)!.id
        precondition(Transfer.claim(chosen, in: root, now: now) == "Second")
        precondition(Transfer.claim(chosen, in: root, now: now) == nil)
        try Transfer.offer("Expire", in: root, now: now)
        precondition(Transfer.pending(in: root, now: now.addingTimeInterval(120)) == nil)
        print("PASS 45-minute abrupt exit, checkpoint, WAV repair, tail sample, Apple WAV interruption, short recording rejection, write failure, revisions, no signal, keyboard handoff")
    }

    private static func header() -> Data {
        var head = Data("RIFF".utf8)
        func put(_ value: UInt32) {
            head.append(withUnsafeBytes(of: value.littleEndian) { Data($0) })
        }
        put(36)
        head.append(Data("WAVEfmt ".utf8))
        for field: UInt32 in [16, 0x00010001, 16_000, 32_000, 0x00100002] { put(field) }
        head.append(Data("data".utf8))
        put(0)
        return head
    }

    private static func interruptedCapture(in root: URL) throws {
        let take = try Take.start(in: root)
        try header().write(to: take.audio)
        let append = try FileHandle(forWritingTo: take.audio)
        try append.seekToEnd()
        let minute = Data(repeating: 0, count: 32_000 * 60)
        for _ in 0..<45 { try append.write(contentsOf: minute) }
        try append.write(contentsOf: Data([0x20, 0x11, 0x30]))
        try take.checkpoint()
        // No close, final header, marker, or normal shutdown.
        withExtendedLifetime(append) { Darwin._exit(0) }
    }

    private static func interruptedAppleWriter(in root: URL) throws {
        let take = try Take.start(in: root)
        let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16_000,
                                   channels: 1, interleaved: true)!
        let file = try AVAudioFile(forWriting: take.audio, settings: format.settings,
                                   commonFormat: .pcmFormatInt16, interleaved: true)
        let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 16_000)!
        buffer.frameLength = 16_000
        memset(buffer.int16ChannelData![0], 0, 32_000)
        for _ in 0..<10 { try file.write(from: buffer) }
        try take.checkpoint()
        withExtendedLifetime(file) { Darwin._exit(0) }
    }
}
