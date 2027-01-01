import Foundation

/// A name or term the person wants spelled one way, and how it gets misheard.
struct Word: Codable, Equatable, Identifiable, Sendable {
    let term: String
    var soundsLike: [String] = []
    var id: String { "vocab/" + term.lowercased() }

    enum CodingKeys: String, CodingKey {
        case term, soundsLike = "sounds_like"
    }
}

/// One setting from the account. This phone understands words and model
/// names, and ignores anything meant only for a desktop.
struct Shared: Decodable, Sendable {
    let word: Word?
    let text: String?
    let removed: Bool

    init(from decoder: Decoder) throws {
        let value = try decoder.singleValueContainer()
        removed = value.decodeNil()
        word = try? value.decode(Word.self)
        text = try? value.decode(String.self)
    }
}

/// The phone's own copy works offline and without an account. A sync adds
/// what the other devices know and sends back what changed here.
struct Vocabulary: Sendable {
    static let limit = 500
    #if canImport(Darwin)
        static let current = Vocabulary(base: .applicationSupportDirectory)
    #endif
    private static let lock = NSLock()

    private struct Saved: Codable {
        var words = [Word]()
        var choices = [String: String]()
    }
    private let file: URL

    init(base: URL) { file = base.appending(path: "Vocabulary.json") }

    private func read() -> Saved? {
        guard FileManager.default.fileExists(atPath: file.path) else { return Saved() }
        return (try? Data(contentsOf: file)).flatMap { try? JSONDecoder().decode(Saved.self, from: $0) }
    }

    @discardableResult private func update(_ change: (inout Saved) -> Void) -> Bool {
        Self.lock.withLock {
            // Never replace a file that can't be read, such as before first unlock.
            guard var saved = read() else { return false }
            change(&saved)
            guard let data = try? JSONEncoder().encode(saved) else { return false }
            try? FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            return (try? data.write(to: file, options: .atomic)) != nil
        }
    }

    var words: [Word] { Self.lock.withLock { read()?.words ?? [] } }

    /// `nil` when the file can't be read, which must not look like a removal.
    var sending: [String: Word]? {
        Self.lock.withLock { read() }.map { saved in
            Dictionary(saved.words.map { ($0.id, $0) }, uniquingKeysWith: { first, _ in first })
        }
    }

    @discardableResult func add(_ term: String, soundsLike: String = "") -> Bool {
        func tidy(_ text: some StringProtocol) -> String {
            text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        }
        let term = tidy(term)
        guard !term.isEmpty, term.count <= 64 else { return false }
        let heard = soundsLike.split(separator: ",").map(tidy).filter {
            !$0.isEmpty && $0.count <= 64 && $0.lowercased() != term.lowercased()
        }
        var added = false
        let saved = update { saved in
            let word = Word(term: term, soundsLike: Array(heard.prefix(16)))
            if let at = saved.words.firstIndex(where: { $0.id == word.id }) {
                saved.words[at] = word
                added = true
            } else if saved.words.count < Self.limit {
                saved.words.append(word)
                added = true
            }
        }
        return saved && added
    }

    func remove(_ word: Word) {
        update { $0.words.removeAll { $0.id == word.id } }
    }

    /// Apply only what differs from what was sent. An edit made here during
    /// the sync stays, and goes out with the next one.
    func receive(_ shared: [String: Shared], sent: [String: Word]) {
        guard !shared.isEmpty else { return }
        update { saved in
            for (key, value) in shared.sorted(by: { $0.key < $1.key }) {
                if key.hasPrefix("config/") {
                    saved.choices[key] = value.text
                } else if key.hasPrefix("vocab/") {
                    let at = saved.words.firstIndex { $0.id == key }
                    if let word = value.word, word != sent[key] {
                        if let at { saved.words[at] = word }
                        else if saved.words.count < Self.limit { saved.words.append(word) }
                    } else if value.removed, sent[key] != nil, let at {
                        saved.words.remove(at: at)
                    }
                }
            }
        }
    }

    /// The OpenRouter model chosen for a style on any device. A model from
    /// another provider can't be used with an OpenRouter key.
    func model(for style: String) -> (name: String, effort: String?)? {
        let choices = Self.lock.withLock { read()?.choices ?? [:] }
        func choice(_ name: String) -> String? {
            choices["config/post_processing.\(name)"].flatMap { $0.isEmpty ? nil : $0 }
        }
        let prefix = style == "elevate" ? "elevate_" : ""
        let picked = choice("\(style)_selection")
        guard let name = picked ?? choice(prefix + "model"), name.contains("/"), !name.hasPrefix("gemini:")
        else { return nil }
        // A level saved for this model wins over the older one for the style.
        let level = choice("\(style).reasoning/\(name)") ?? (picked == nil ? choice(prefix + "reasoning_effort") : nil)
        return (name, level)
    }

    // Keep the smaller instruction budget on device. The cloud editor can
    // receive the same saved spellings as cloud transcription.
    var hint: String { hint(for: words) }
    var localHint: String { hint(for: words.prefix(80)) }

    private func hint(for words: some Sequence<Word>) -> String {
        let terms = words.map(\.term)
        return terms.isEmpty ? "" :
            "Preferred domain spellings when contextually appropriate: \(terms.joined(separator: ", "))."
    }

    /// Spell saved words the person's way, whole words only. One pass, so a
    /// correction is never corrected again.
    func corrected(_ text: String) -> String {
        var spellings = [String: String]()
        let words = words
        for word in words { spellings[word.term.lowercased()] = word.term }
        for word in words {
            for heard in word.soundsLike where spellings[heard.lowercased()] == nil {
                spellings[heard.lowercased()] = word.term
            }
        }
        let choices = spellings.keys.sorted { ($0.count, $1) > ($1.count, $0) }
            .map(NSRegularExpression.escapedPattern(for:)).joined(separator: "|")
        guard !choices.isEmpty,
              let pattern = try? NSRegularExpression(pattern: "(?<![\\w])(?:\(choices))(?![\\w])", options: .caseInsensitive)
        else { return text }
        let source = text as NSString
        var output = "", end = 0
        for match in pattern.matches(in: text, range: NSRange(location: 0, length: source.length)) {
            let heard = source.substring(with: match.range)
            output += source.substring(with: NSRange(location: end, length: match.range.location - end))
            output += spellings[heard.lowercased()] ?? heard
            end = match.range.location + match.range.length
        }
        return output + source.substring(from: end)
    }
}
