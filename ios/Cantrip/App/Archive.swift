import AVFAudio
import Darwin
import Foundation

/// The directory is the identity. No separate index can orphan an interrupted note.
struct Take: Identifiable, Hashable, Sendable {
    let folder: URL
    let created: Date

    var id: URL { folder }
    var audio: URL { folder.appending(path: "audio.wav") }
    var hasAudio: Bool { FileManager.default.fileExists(atPath: audio.path) }
    var complete: Bool {
        let values = try? marker.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey])
        return values?.isRegularFile == true && values?.isSymbolicLink == false
    }
    private var marker: URL { folder.appending(path: "captured") }

    static func start(in root: URL) throws -> Take {
        let directory = root.appending(path: UUID().uuidString, directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true,
                                                attributes: [.posixPermissions: 0o700])
        #if os(iOS)
        try FileManager.default.setAttributes([.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication],
                                              ofItemAtPath: directory.path)
        #endif
        return Take(folder: directory.resolvingSymlinksInPath(), created: Date())
    }

    static func list(in root: URL) throws -> [Take] {
        try FileManager.default.contentsOfDirectory(at: root, includingPropertiesForKeys: [.creationDateKey])
            .compactMap { folder in
                guard UUID(uuidString: folder.lastPathComponent) != nil,
                      try folder.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink != true
                else { return nil }
                let created = try folder.resourceValues(forKeys: [.creationDateKey]).creationDate ?? .distantPast
                let take = Take(folder: folder.resolvingSymlinksInPath(), created: created)
                if take.hasAudio { return take }
                // A missing WAV must never hide surviving text.
                return (try? take.versions().isEmpty) == false ? take : nil
            }
            .sorted { $0.created > $1.created }
    }

    /// Synchronize bytes already emitted by the recorder. Audio still in the
    /// capture framework's internal buffers cannot be forced out by this call.
    func checkpoint() throws {
        let handle = try FileHandle(forWritingTo: audio)
        defer { try? handle.close() }
        try handle.synchronize()
    }

    // File imports have exact frame counts. For a live recording only,
    // the recorder's pre-stop clock can lead the file by an I/O buffer.
    func finish(recorded: TimeInterval, confirmedBuffer: TimeInterval = 0) throws {
        try checkpoint()
        let file = try AVAudioFile(forReading: audio)
        let rate = file.processingFormat.sampleRate
        let allowance = confirmedBuffer.isFinite ? min(max(confirmedBuffer, 0), 0.050, recorded * 0.01) : 0
        guard recorded.isFinite, recorded > 0, rate.isFinite, rate > 0, file.length > 0,
              Double(file.length) + 1 >= (recorded - allowance) * rate,
              let tail = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: 1)
        else { throw NoteError.incomplete }
        file.framePosition = file.length - 1
        try file.read(into: tail, frameCount: 1)
        guard tail.frameLength == 1 else { throw NoteError.incomplete }
        try Data().write(to: marker, options: .atomic)
    }

    private var report: URL { folder.appending(path: "recording-check.json") }

    var warning: String {
        let result = (try? Data(contentsOf: report)).flatMap { try? JSONDecoder().decode(RecordingCheck.self, from: $0) }
        return result?.issue.message ?? "Can’t verify how this recording ended. Check the audio."
    }

    /// A clean Stop needs independent confirmation from the audio writer
    /// and a readable file through the expected end. Only that path marks
    /// the recording complete. Keep diagnostics free of speech and paths.
    func finalize(_ stop: RecordingStop, recorded: Double, buffer: Double) -> RecordingIssue? {
        let issue: RecordingIssue
        switch stop {
        case .confirmed:
            do {
                try finish(recorded: recorded, confirmedBuffer: buffer)
                return nil
            } catch NoteError.incomplete {
                issue = .short
            } catch {
                issue = .verification
            }
        case .interrupted: issue = .interrupted
        case .encoderFailed: issue = .encoder
        case .unconfirmed: issue = .unconfirmed
        case .storageFailed: issue = .storage
        }
        try? checkpoint()
        let file = try? AVAudioFile(forReading: audio)
        let check = RecordingCheck(issue: issue, clock: recorded, buffer: buffer,
                                   frames: file?.length, rate: file?.processingFormat.sampleRate)
        try? JSONEncoder().encode(check).write(to: report, options: .atomic)
        return issue
    }

    /// Recover only the recorder's mono PCM format. A crash can leave a valid
    /// RIFF file with a stale size. Repair a separate copy, never the source.
    func playable() throws -> URL {
        guard hasAudio else { throw NoteError.empty }
        guard !complete else { return audio }
        let handle = try FileHandle(forReadingFrom: audio)
        defer { try? handle.close() }
        let size = try handle.seekToEnd()
        try handle.seek(toOffset: 0)
        let head = try handle.read(upToCount: 65_536) ?? Data()
        func value(_ offset: Int) -> UInt32 {
            head[offset..<(offset + 4)].enumerated().reduce(0) {
                $0 | (UInt32($1.element) << (8 * $1.offset))
            }
        }
        guard head.count >= 44, head.prefix(4) == Data("RIFF".utf8),
              head[8..<12] == Data("WAVE".utf8) else { throw NoteError.empty }
        var offset = 12
        var pcm = false
        while offset + 8 <= head.count {
            let tag = head[offset..<(offset + 4)]
            let count = Int(value(offset + 4))
            if tag == Data("fmt ".utf8), count >= 16, offset + 24 <= head.count {
                pcm = value(offset + 8) == 0x00010001 && value(offset + 12) == 16000
                    && value(offset + 20) == 0x00100002
            }
            if tag == Data("data".utf8), pcm {
                let bytes = (size - UInt64(offset + 8)) & ~UInt64(1)
                guard bytes > 0, size <= UInt32.max else { throw NoteError.empty }
                if UInt64(count) == bytes && UInt64(value(4)) == size - 8 { return audio }
                let copy = folder.appending(path: "recovered.wav")
                if FileManager.default.fileExists(atPath: copy.path) { return copy }
                let staging = folder.appending(path: ".repair-\(UUID().uuidString)")
                defer { try? FileManager.default.removeItem(at: staging) }
                try FileManager.default.copyItem(at: audio, to: staging)
                let out = try FileHandle(forWritingTo: staging)
                defer { try? out.close() }
                try out.truncate(atOffset: bytes + UInt64(offset + 8))
                for (position, length) in [(4, bytes + UInt64(offset)), (offset + 4, bytes)] {
                    try out.seek(toOffset: UInt64(position))
                    try out.write(contentsOf: withUnsafeBytes(of: UInt32(length).littleEndian) { Data($0) })
                }
                try out.synchronize()
                try FileManager.default.moveItem(at: staging, to: copy)
                return copy
            }
            offset += 8 + count + (count & 1)
        }
        throw NoteError.empty
    }

    func versions() throws -> [URL] {
        try FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
            .filter { $0.lastPathComponent.hasPrefix("raw-") && $0.pathExtension == "txt" }
            .sorted { $0.lastPathComponent > $1.lastPathComponent }
    }

    func save(_ transcript: String) throws {
        guard !transcript.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw NoteError.noWords
        }
        _ = try publish(transcript, prefix: "raw-", latest: versions().first)
    }

    /// A concurrent writer may see the same sequence. The kernel must claim
    /// the destination and publish the bytes in one operation. A preflight
    /// existence check followed by a regular rename can lose an acknowledged save.
    func publish(_ text: String, prefix: String, latest: URL?) throws -> URL {
        let digits = latest?.deletingPathExtension().lastPathComponent.dropFirst(prefix.count)
        var sequence = digits.flatMap { Int($0) } ?? 0
        let pending = folder.appending(path: ".transcript-\(UUID().uuidString)")
        defer { try? FileManager.default.removeItem(at: pending) }
        try Data(text.utf8).write(to: pending, options: .withoutOverwriting)
        let handle = try FileHandle(forWritingTo: pending)
        defer { try? handle.close() }
        try handle.synchronize()
        while sequence < 99_999_999 {
            sequence += 1
            let file = folder.appending(path: prefix + String(format: "%08d.txt", sequence))
            if renamex_np(pending.path, file.path, UInt32(RENAME_EXCL)) == 0 {
                return file.resolvingSymlinksInPath()
            }
            let code = errno
            guard code == EEXIST else { throw POSIXError(POSIXErrorCode(rawValue: code) ?? .EIO) }
        }
        throw CocoaError(.fileWriteOutOfSpace)
    }
}

enum NoteError: LocalizedError {
    case empty, incomplete, noWords, unavailable
    var errorDescription: String? {
        switch self {
        case .empty: "No playable audio found. You can still export the original file."
        case .incomplete: "The saved recording may end early. Check the audio."
        case .noWords: "No speech detected. Your audio is still available."
        case .unavailable: "On-device transcription is unavailable for this device or language."
        }
    }
}

enum RecordingStop: Sendable {
    case confirmed, interrupted, encoderFailed, unconfirmed, storageFailed
}

/// The writer and the last disk checkpoint can finish in either order.
/// Success cannot erase a failure. A later interruption after Stop has
/// already been confirmed belongs to the next session.
struct RecordingEnd {
    private(set) var result: RecordingStop?

    mutating func receive(_ event: RecordingStop) {
        if result == nil || event == .storageFailed || (event == .encoderFailed && result == .confirmed) {
            result = event
        }
    }
}

enum RecordingIssue: String, Codable, Sendable {
    case interrupted, encoder, short, verification, unconfirmed, storage

    var message: String {
        switch self {
        case .interrupted: "Recording interrupted. Check where the audio ends."
        case .encoder: "The recorder reported a write error. Check the saved audio."
        case .short: "The audio may end early. Check the last few seconds."
        case .verification: "Can’t verify the saved file. Check the audio and available storage."
        case .unconfirmed: "The recorder didn’t confirm the stop. Check the saved audio."
        case .storage: "Recording stopped. Check storage and review the saved audio."
        }
    }
}

private struct RecordingCheck: Codable {
    let issue: RecordingIssue
    let clock: Double
    let buffer: Double
    let frames: Int64?
    let rate: Double?
}

struct InputWatch {
    /// Weight sustained voice more than isolated clicks. Clip only at
    /// the top of the useful speech range, leaving room for syllables.
    static func level(average: Float, peak: Float) -> Double {
        guard average.isFinite, peak.isFinite, peak > -62 else { return 0 }
        let db = 0.75 * Double(average) + 0.25 * Double(peak)
        return min(1, max(0, (db + 55) / 43))
    }

    private var lastSignal = 0.0
    private var lastFrame = 0.0
    private var audioTime = 0.0
    mutating func observe(elapsed: Double, recorded: Double, peakDB: Float) -> Bool {
        if recorded > audioTime {
            lastFrame = elapsed
            audioTime = recorded
            if peakDB > -62 { lastSignal = elapsed }
        }
        return elapsed - lastFrame >= 2 || elapsed - lastSignal >= 2
    }
}
