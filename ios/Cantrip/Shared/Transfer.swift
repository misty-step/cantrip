import Darwin
import Foundation

/// One explicit offer to the companion keyboard. A two-minute validity
/// window limits access. The source always stays in the containing app.
struct Transfer: Codable {
    let id: UUID
    let issued: Date
    let text: String

    static var container: URL? {
        FileManager.default.containerURL(
            forSecurityApplicationGroupIdentifier: "group.io.mistystep.cantrip.mobile"
        )
    }

    // Serialize replacement and consumption across processes. A stale tap
    // must never consume a newer offer or duplicate the previous insertion.
    private static func access<T>(_ directory: URL, _ body: (URL) throws -> T) throws -> T {
        let lock = Darwin.open(directory.appending(path: ".offer.lock").path, O_CREAT | O_RDWR, 0o600)
        guard lock >= 0 else { throw CocoaError(.fileWriteNoPermission) }
        defer { Darwin.close(lock) }
        guard flock(lock, LOCK_EX | LOCK_NB) == 0 else { throw CocoaError(.fileLocking) }
        return try body(directory.appending(path: "offer.json"))
    }

    static func offer(_ text: String, in directory: URL, now: Date = Date()) throws {
        let data = try JSONEncoder().encode(Transfer(id: UUID(), issued: now, text: text))
        try access(directory) { url in
            #if os(iOS)
            try data.write(to: url, options: [.atomic, .completeFileProtection])
            #else
            try data.write(to: url, options: .atomic)
            #endif
        }
    }

    private static func read(_ url: URL, now: Date) throws -> Transfer? {
        let value = try JSONDecoder().decode(Self.self, from: Data(contentsOf: url))
        guard (0..<120).contains(now.timeIntervalSince(value.issued)) else {
            try FileManager.default.removeItem(at: url)
            return nil
        }
        return value
    }

    static func pending(in directory: URL, now: Date = Date()) -> Transfer? {
        try? access(directory) { try read($0, now: now) }
    }

    static func claim(_ id: UUID, in directory: URL, now: Date = Date()) -> String? {
        try? access(directory) { url -> String? in
            guard let offer = try read(url, now: now), offer.id == id else { return nil }
            try FileManager.default.removeItem(at: url)
            return offer.text
        }
    }
}
