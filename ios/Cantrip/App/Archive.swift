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
    var complete: Bool { FileManager.default.fileExists(atPath: marker.path) }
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

    func finish(recorded: TimeInterval) throws {
        try checkpoint()
        let file = try AVAudioFile(forReading: audio)
        let rate = file.processingFormat.sampleRate
        // A readable header or a nonempty prefix is not proof that the tail
        // reached disk. Allow one frame for the clock's rounding.
        guard file.length > 0, Double(file.length) + 1 >= recorded * rate,
              let tail = AVAudioPCMBuffer(pcmFormat: file.processingFormat, frameCapacity: 1)
        else { throw NoteError.incomplete }
        file.framePosition = file.length - 1
        try file.read(into: tail, frameCount: 1)
        guard tail.frameLength == 1 else { throw NoteError.incomplete }
        try Data().write(to: marker, options: .atomic)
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

struct InputWatch {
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
