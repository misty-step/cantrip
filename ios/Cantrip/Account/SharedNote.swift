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
