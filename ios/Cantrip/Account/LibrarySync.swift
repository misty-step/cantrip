import Foundation

struct SharedNote: Codable, Identifiable, Sendable, Equatable {
    let id: String
    let date: Date
    let audio: [String]
    let size: Int
    let texts: [String: String]

    var versions: [String] {
        let names = texts.keys.sorted(by: >)
        let mac = ["final.txt", "processed.txt", "raw.txt"].filter { texts[$0] != nil }
        let phone = names.filter { $0.hasPrefix("raw-") }.flatMap { source in
            let number = source.dropFirst(4).prefix(8)
            return [source] + ["clean", "elevate"].flatMap { mode in
                names.filter { $0.hasPrefix("\(mode)-\(number)-") }
            }
        }
        return mac + phone
    }

    var title: String {
        let first = versions.first ?? ""
        let text = texts["title.txt"] ?? texts["subject-" + first] ?? texts[first]
        let words = text?.prefix(180).split(whereSeparator: \.isWhitespace).prefix(10).joined(separator: " ") ?? ""
        return words.isEmpty ? "Voice note" : String(words.prefix(90))
    }

    func matches(_ query: String) -> Bool {
        query.isEmpty || title.localizedCaseInsensitiveContains(query)
            || texts.values.contains { $0.localizedCaseInsensitiveContains(query) }
    }

    func label(_ name: String) -> String {
        if name == "processed.txt" { return "Edited" }
        if name == "final.txt" { return "Final" }
        let mode = name.split(separator: ".").first?.split(separator: "-").first.map(String.init) ?? "Text"
        let same = versions.filter { $0.hasPrefix(mode + "-") }
        if same.count > 1, let i = same.firstIndex(of: name) {
            return "\(mode.capitalized) · \(same.count - i)"
        }
        return mode.capitalized
    }

}

struct LibrarySync: Sendable {
    let login: Login
    let base: URL
    private var fm: FileManager { .default }
    private let block = 512 * 1024
    private var local: String { login.owner ? "mac" : "ios" }
    private var peer: String { login.owner ? "ios" : "mac" }
    private var cache: URL {
        base.appending(path: "Account").appending(path: login.seal.tag(Data("cache".utf8)))
    }
    private func prepare() throws {
        try fm.createDirectory(at: cache, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        guard directory(cache) else { throw LinkFailure.corrupt }
        var url = cache
        var flags = URLResourceValues()
        flags.isExcludedFromBackup = true
        try url.setResourceValues(flags)
    }
    private func directory(_ url: URL) -> Bool {
        let info = try? url.resourceValues(forKeys: [.isDirectoryKey, .isSymbolicLinkKey])
        return info?.isDirectory == true && info?.isSymbolicLink == false
    }
    private func regular(_ url: URL) -> URLResourceValues? {
        guard
            let info = try? url.resourceValues(forKeys: [
                .isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey, .contentModificationDateKey,
            ]),
            info.isRegularFile == true, info.isSymbolicLink == false
        else { return nil }
        return info
    }
    private func source(_ folder: URL) -> Date? {
        let name = folder.lastPathComponent
        if login.owner {
            guard name.range(of: #"^[0-9]{13}-[0-9]+-[0-9]+$"#, options: .regularExpression) != nil,
                let milliseconds = Double(name.prefix(13))
            else { return nil }
            return Date(timeIntervalSince1970: milliseconds / 1000)
        }
        guard UUID(uuidString: name) != nil else { return nil }
        return try? folder.resourceValues(forKeys: [.creationDateKey]).creationDate
    }

    private func include(_ name: String) -> Bool {
        if login.owner { return ["raw.txt", "processed.txt", "final.txt"].contains(name) }
        return name == "title.txt"
            || name.range(
                of:
                    #"^(?:(?:raw|subject-raw)-[0-9]{8}|(?:clean|elevate)-[0-9]{8}-[0-9]{8})\.txt$"#,
                options: .regularExpression) != nil
    }

    // This sidecar contains only authenticated opaque identifiers and local file stamps.
    private struct Progress: Codable {
        let stamp: String
        var audio = [String]()
        var revision: String?
    }

    func publish(since: Date, peer: String) async throws {
        try prepare()
        let root = base.appending(path: login.owner ? "archive" : "Takes")
        guard directory(root) else { return }
        let folders = try fm.contentsOfDirectory(
            at: root, includingPropertiesForKeys: [.isDirectoryKey, .creationDateKey])
        let pending: [(URL, Date)] = folders.compactMap { url in
            guard directory(url), let date = source(url), date >= since,
                regular(url.appending(path: "captured")) != nil
            else { return nil }
            return (url, date)
        }
        var issue: Error?
        for (folder, date) in pending.sorted(by: { $0.1 > $1.1 }) {
            try Task.checkCancellation()
            do { try await upload(folder, date: date, peer: peer) } catch LinkFailure.large {
                issue = LinkFailure.large
            } catch let error as CocoaError { issue = error }
        }
        if let issue { throw issue }
    }

    private func upload(_ folder: URL, date: Date, peer: String) async throws {
        let wav = folder.appending(path: "audio.wav")
        guard let info = regular(wav), let size = info.fileSize, size > 44,
            let modified = info.contentModificationDate
        else { return }
        guard size < 1_000_000_000 else { throw LinkFailure.large }
        let id = login.seal.tag(Data("\(local)/\(folder.lastPathComponent)".utf8))
        let sidecar = cache.appending(path: id + ".sent")
        let stamp = "\(modified.timeIntervalSince1970)/\(size)"
        var progress = Progress(stamp: stamp)
        if let data = try? Data(contentsOf: sidecar),
            let clear = try? login.seal.decrypt(data, "progress/" + id),
            let old = try? JSONDecoder().decode(Progress.self, from: clear), old.stamp == stamp
        {
            progress = old
        }
        func checkpoint() throws {
            let bytes = try JSONEncoder().encode(progress)
            try login.seal.encrypt(bytes, "progress/" + id).write(to: sidecar, options: .atomic)
        }
        var texts: [String: String] = [:]
        var total = 0
        for file in try fm.contentsOfDirectory(at: folder, includingPropertiesForKeys: nil) {
            guard include(file.lastPathComponent), let length = regular(file)?.fileSize, length > 0 else {
                continue
            }
            total += length
            guard total <= 580_000 else { throw LinkFailure.large }
            texts[file.lastPathComponent] = try String(contentsOf: file, encoding: .utf8)
        }
        let handle = try FileHandle(forReadingFrom: wav)
        defer { try? handle.close() }
        let header = try handle.read(upToCount: 12) ?? Data()
        guard header.starts(with: "RIFF".utf8), header.suffix(4).elementsEqual("WAVE".utf8) else {
            throw LinkFailure.corrupt
        }
        var offset = progress.audio.count * block
        try handle.seek(toOffset: UInt64(min(offset, size)))
        if offset < size {
            let chunks = (size + block - 1) / block
            let estimate = size - offset + (chunks - progress.audio.count) * 544 + chunks * 68 + total + 2048
            _ = try await Wire.call(
                Request(id: login.id, op: "reserve", tokenHash: peer, name: id, amount: estimate),
                token: login.token)
        }
        while offset < size {
            try Task.checkCancellation()
            let length = min(block, size - offset)
            guard let bytes = try handle.read(upToCount: length), bytes.count == length else {
                throw LinkFailure.corrupt
            }
            let key = login.seal.tag(bytes)
            let value = try login.seal.encrypt(bytes, "\(local)/audio/\(key)")
            _ = try await login.send("chunk", hash: peer, name: key, value: value)
            progress.audio.append(key)
            offset += length
            try checkpoint()
        }
        guard regular(folder.appending(path: "captured")) != nil,
            regular(wav)?.contentModificationDate == modified
        else { return }
        let note = SharedNote(id: id, date: date, audio: progress.audio, size: size, texts: texts)
        let encoder = JSONEncoder()
        encoder.outputFormatting = [.sortedKeys, .withoutEscapingSlashes]
        let bytes = try encoder.encode(note)
        guard bytes.count <= 610_000 else { throw LinkFailure.large }
        let rev = login.seal.tag(bytes)
        if progress.revision != rev {
            try Task.checkCancellation()
            let value = try login.seal.encrypt(bytes, "\(local)/note/\(id)/\(rev)")
            _ = try await login.send("put", hash: peer, name: id, value: value, version: rev)
            progress.revision = rev
            try checkpoint()
        }
    }

    func inbox() async throws -> [SharedNote] {
        try prepare()
        var notes: [SharedNote] = []
        var cursor: String?
        repeat {
            try Task.checkCancellation()
            guard let records = try await login.send("list", cursor: cursor).records else {
                throw LinkFailure.corrupt
            }
            if records.isEmpty { break }
            for entry in records {
                try Task.checkCancellation()
                guard Seal.valid(entry.name), Seal.valid(entry.version), entry.name > (cursor ?? "") else {
                    throw LinkFailure.corrupt
                }
                cursor = entry.name
                let file = cache.appending(path: entry.name + ".received")
                let purpose = "\(peer)/note/\(entry.name)/\(entry.version)"
                let bytes: Data
                if let data = try? Data(contentsOf: file), let valid = try? login.seal.decrypt(data, purpose) {
                    bytes = valid
                } else {
                    guard let data = try await login.send("get", name: entry.name).value else {
                        throw LinkFailure.corrupt
                    }
                    bytes = try login.seal.decrypt(data, purpose)
                    try data.write(to: file, options: .atomic)
                }
                let note = try JSONDecoder().decode(SharedNote.self, from: bytes)
                guard note.id == entry.name, note.date >= Date(timeIntervalSince1970: 0), note.date < .distantFuture,
                    note.size > 44, note.size < 1_000_000_000,
                    note.audio.count == (note.size + block - 1) / block,
                    note.audio.allSatisfy(Seal.valid)
                else { throw LinkFailure.corrupt }
                notes.append(note)
            }
            if records.count < 250 { break }
        } while true
        return notes.sorted { $0.date > $1.date }
    }

    func download(_ note: SharedNote) async throws -> URL {
        try prepare()
        let scratch = cache.appending(path: UUID().uuidString)
        let destination = cache.appending(path: note.id + ".wav")
        guard Seal.valid(note.id),
            fm.createFile(
                atPath: scratch.path, contents: nil,
                attributes: [.posixPermissions: 0o600])
        else { throw LinkFailure.corrupt }
        defer { try? fm.removeItem(at: scratch) }
        let handle = try FileHandle(forWritingTo: scratch)
        defer { try? handle.close() }
        var received = 0
        for key in note.audio {
            try Task.checkCancellation()
            let box = try await login.send("audio", name: key).value
            let bytes = try login.seal.decrypt(box, "\(peer)/audio/\(key)")
            guard bytes.count == min(block, note.size - received), login.seal.tag(bytes) == key else {
                throw LinkFailure.corrupt
            }
            try handle.write(contentsOf: bytes)
            received += bytes.count
        }
        try handle.close()
        guard received == note.size else { throw LinkFailure.corrupt }
        if fm.fileExists(atPath: destination.path) {
            _ = try fm.replaceItemAt(destination, withItemAt: scratch)
        } else {
            try fm.moveItem(at: scratch, to: destination)
        }
        return destination
    }
}
