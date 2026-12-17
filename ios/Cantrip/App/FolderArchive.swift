import AVFAudio
import CryptoKit
import Foundation

/// A folder the user owns. A separate directory per note, ordinary WAV and
/// UTF-8, no credential material, job receipts, scratch files or app database.
/// Each participant only publishes immutable files. Absence never means delete.
enum FolderArchive {
    private static var fm: FileManager { .default }
    enum Issue: Error { case invalid, conflict }

    static func dataFile(_ name: String) -> Bool {
        name.wholeMatch(of: /(?:raw|subject-raw)-[0-9]{8}\.txt|(?:clean|elevate)-[0-9]{8}-[0-9]{8}\.txt/) != nil
    }

    static func directory(_ url: URL) throws {
        if !fm.fileExists(atPath: url.path) {
            try fm.createDirectory(at: url, withIntermediateDirectories: false)
        }
        let attrs = try url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        guard attrs.isDirectory == true, attrs.isSymbolicLink != true else { throw Issue.invalid }
    }

    private static func size(_ url: URL) throws -> Int {
        let attrs = try url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey])
        guard attrs.isRegularFile == true, attrs.isSymbolicLink != true, let size = attrs.fileSize, size > 0
        else { throw Issue.invalid }
        return size
    }

    private static func digest(_ file: URL) throws -> String {
        var hash = SHA256()
        let reader = try FileHandle(forReadingFrom: file)
        defer { try? reader.close() }
        while let data = try reader.read(upToCount: 256 * 1024), !data.isEmpty {
            try Task.checkCancellation()
            hash.update(data: data)
        }
        return hash.finalize().map { String(format: "%02x", $0) }.joined()
    }

    /// Publish only complete bytes, even if the file provider stops mid-copy.
    private static func copy(_ source: URL, to target: URL, audio: Bool = false) throws {
        let length = try size(source)
        guard audio || length <= 16 * 1024 * 1024 else { throw Issue.invalid }
        if fm.fileExists(atPath: target.path) {
            guard try size(target) == length,
                  audio || fm.contentsEqual(atPath: source.path, andPath: target.path)
            else { throw Issue.conflict }
            return
        }
        let pending = target.deletingLastPathComponent().appending(path: ".\(UUID().uuidString)")
        defer { try? fm.removeItem(at: pending) }
        if audio {
            try fm.copyItem(at: source, to: pending)
        } else {
            let bytes = try Data(contentsOf: source)
            guard String(data: bytes, encoding: .utf8) != nil else { throw Issue.invalid }
            try bytes.write(to: pending, options: .withoutOverwriting)
        }
        try Task.checkCancellation()
        try fm.moveItem(at: pending, to: target)
    }

    struct Seal: Codable {
        let created: Date
        let bytes: Int
        let sha256: String
    }

    static func publish(_ note: Take, to folder: URL) throws {
        guard note.complete, note.hasAudio, UUID(uuidString: note.folder.lastPathComponent) != nil else { return }
        let destination = folder.appending(path: note.folder.lastPathComponent, directoryHint: .isDirectory)
        try directory(destination)
        let audio = destination.appending(path: "audio.wav")
        let marker = destination.appending(path: "recording.json")
        try copy(note.audio, to: audio, audio: true)
        if !fm.fileExists(atPath: marker.path) {
            let hash = try digest(note.audio)
            guard try digest(audio) == hash else { throw Issue.conflict }
            let seal = Seal(created: note.created, bytes: try size(audio), sha256: hash)
            try JSONEncoder().encode(seal).write(to: marker, options: [.atomic])
        } else {
            let seal = try readSeal(marker)
            guard try size(note.audio) == seal.bytes, try digest(note.audio) == seal.sha256,
                  try digest(audio) == seal.sha256
            else { throw Issue.conflict }
        }
        for file in try fm.contentsOfDirectory(at: note.folder, includingPropertiesForKeys: nil) {
            try Task.checkCancellation()
            let name = file.lastPathComponent
            if dataFile(name) {
                try copy(file, to: destination.appending(path: name))
            } else if name == "title.txt" {
                let date = try file.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate
                let stamp = Int((date ?? note.created).timeIntervalSince1970 * 1_000_000)
                try copy(file, to: destination.appending(path: "title-\(stamp).txt"))
            }
        }
    }

    private static func readSeal(_ file: URL) throws -> Seal {
        guard try size(file) < 2048 else { throw Issue.invalid }
        return try JSONDecoder().decode(Seal.self, from: Data(contentsOf: file))
    }

    /// Explicitly restore a missing take only. Never change a live local note,
    /// its jobs or its revisions in response to a remote update.
    static func restore(_ folder: URL, in root: URL) throws -> Bool {
        guard let id = UUID(uuidString: folder.lastPathComponent) else { return false }
        let target = root.appending(path: id.uuidString, directoryHint: .isDirectory)
        guard !fm.fileExists(atPath: target.path) else { return false }
        try directory(folder)
        let seal = try readSeal(folder.appending(path: "recording.json"))
        let audio = folder.appending(path: "audio.wav")
        guard try size(audio) == seal.bytes else { throw Issue.invalid }
        let staging = root.appending(path: ".restore-\(UUID().uuidString)", directoryHint: .isDirectory)
        try fm.createDirectory(at: staging, withIntermediateDirectories: false, attributes: [.posixPermissions: 0o700])
        defer { try? fm.removeItem(at: staging) }
        let note = Take(folder: staging, created: seal.created)
        try copy(audio, to: note.audio, audio: true)
        guard try digest(note.audio) == seal.sha256 else { throw Issue.invalid }
        let file = try AVAudioFile(forReading: note.audio)
        guard file.processingFormat.sampleRate == 16_000, file.processingFormat.channelCount == 1 else {
            throw Issue.invalid
        }
        try note.finish(recorded: Double(file.length) / 16_000)
        let files = try fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)
        for file in files where dataFile(file.lastPathComponent) {
            try copy(file, to: staging.appending(path: file.lastPathComponent))
        }
        if let latest = files.filter({ $0.lastPathComponent.wholeMatch(of: /title-[0-9]{16}\.txt/) != nil })
            .max(by: { $0.lastPathComponent < $1.lastPathComponent }) {
            try copy(latest, to: staging.appending(path: "title.txt"))
        }
        try fm.setAttributes([.creationDate: seal.created], ofItemAtPath: staging.path)
        try Task.checkCancellation()
        try fm.moveItem(at: staging, to: target)
        return true
    }
}
