import AVFAudio
import Foundation

/// A disposable snapshot. Original audio and text files are always authoritative.
struct NoteSummary: Sendable {
    let title: String
    let duration: TimeInterval?
    let bytes: Int64
    let transcript: URL?
    let needsTitle: Bool

    init(_ note: Take) {
        let files = (try? FileManager.default.contentsOfDirectory(
            at: note.folder, includingPropertiesForKeys: [.fileSizeKey])) ?? []
        bytes = files.reduce(0) {
            $0 + Int64((try? $1.resourceValues(forKeys: [.fileSizeKey]).fileSize) ?? 0)
        }
        if let file = try? AVAudioFile(forReading: note.audio), file.length > 0,
           file.processingFormat.sampleRate > 0 {
            duration = Double(file.length) / file.processingFormat.sampleRate
        } else {
            duration = nil
        }
        let raw = try? note.versions().first
        transcript = raw
        let manual = Self.read(note.folder.appending(path: "title.txt"))
        let generated = manual == nil ? raw.flatMap { Self.read(note.generatedTitle(for: $0)) } : nil
        needsTitle = manual == nil && generated == nil && raw != nil
        if let manual {
            title = manual
        } else if let raw, let excerpt = Self.read(raw) {
            let words = excerpt.prefix(90).split(whereSeparator: \.isWhitespace)
            let preview = words.prefix(9).joined(separator: " ") + (words.count > 9 || excerpt.count > 90 ? "…" : "")
            title = generated.flatMap { NoteTitle.checked($0, for: excerpt) } ?? preview
        } else {
            title = "Voice note · " + note.created.formatted(date: .omitted, time: .shortened)
        }
    }

    private static func read(_ url: URL) -> String? {
        guard let text = try? String(contentsOf: url, encoding: .utf8)
            .trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else { return nil }
        return text
    }

    var length: String? {
        guard let duration else { return nil }
        return Duration.seconds(duration).formatted(.time(pattern: duration >= 3600 ? .hourMinuteSecond : .minuteSecond))
    }
}

extension Take {
    func rename(_ title: String) throws {
        let value = title.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.isEmpty else { throw CocoaError(.fileWriteInvalidFileName) }
        try Data(value.utf8).write(to: folder.appending(path: "title.txt"), options: .atomic)
    }

    // A late inference can neither undo a rename nor label another revision.
    func generatedTitle(for raw: URL) -> URL {
        folder.appending(path: "subject-" + raw.lastPathComponent)
    }

    func matches(_ query: String, title: String) -> Bool {
        guard !query.isEmpty, !title.localizedStandardContains(query) else { return true }
        let files = (try? FileManager.default.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil)) ?? []
        for file in files where file.pathExtension == "txt" {
            if Task.isCancelled { return false }
            let name = file.lastPathComponent
            guard name.hasPrefix("raw-") || name.hasPrefix("clean-") || name.hasPrefix("elevate-") else { continue }
            if let text = try? String(contentsOf: file, encoding: .utf8),
               text.localizedStandardContains(query) { return true }
        }
        return false
    }

    func deleteConfirmed(in archive: URL) throws {
        guard UUID(uuidString: folder.lastPathComponent) != nil,
              folder.deletingLastPathComponent().standardizedFileURL.path == archive.resolvingSymlinksInPath().standardizedFileURL.path,
              try folder.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink != true
        else { throw CocoaError(.fileWriteNoPermission) }
        try FileManager.default.removeItem(at: folder)
    }
}
