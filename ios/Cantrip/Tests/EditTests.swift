import Foundation
import NaturalLanguage

@main struct EditTests {
    static func main() async throws {
        titles()
        try revisions()
        try await longTake()
        print("PASS independent edits, retries, source identity, long input, failure and cancellation")
        if CommandLine.arguments.contains("--live") { try await smokeTest() }
    }

    private static func titles() {
        let note = "We need to prepare for the school robotics workshop. Each student will get a kit with spare wheels and batteries."
        let spanish = "Necesitamos preparar el taller de robótica de la escuela para que cada alumno pueda construir su propio robot."
        precondition(NoteTitle.language(of: note)?.rawValue == "en")
        precondition(NoteTitle.checked("## **School robotics workshop**", for: note) == "School robotics workshop")
        precondition(NoteTitle.checked("“Workshop plans for the new school year”", for: note) ==
            "Workshop plans for the new school year")
        precondition(NoteTitle.checked("**Taller de robótica de la escuela**", for: note) == nil)
        precondition(NoteTitle.checked("## 夏休みの工作教室の準備", for: note) == nil)
        precondition(NoteTitle.checked("**Taller de robótica de la escuela**", for: spanish) ==
            "Taller de robótica de la escuela")
        precondition(NoteTitle.checked("New title\nHere is a summary", for: note) == nil)
        precondition(NoteTitle.checked("**", for: note) == nil)
        precondition(NoteTitle.checked(String(repeating: "Word ", count: 9), for: note) == nil)
        print("PASS language-specific plain titles, short names and malformed output")
    }

    private static func revisions() throws {
        let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let note = try Take.start(in: root)
        let other = try Take.start(in: root)
        try note.save("First draft")
        try other.save("Another note")
        let first = try note.versions()[0]
        let initial = try note.saveEdit("Light edit", for: first, mode: .clean)
        let elevated = try note.saveEdit("Polished rewrite", for: first, mode: .elevate)
        try note.save("Second draft")
        let second = try note.versions()[0]
        let revised = try note.saveEdit("Light edit, again", for: first, mode: .clean)
        let latest = try note.saveEdit("Another edit", for: second, mode: .clean)
        let firstClean = try note.edits(for: first, mode: .clean)
        let firstElevated = try note.edits(for: first, mode: .elevate)
        let secondClean = try note.edits(for: second, mode: .clean)
        let secondElevated = try note.edits(for: second, mode: .elevate)
        precondition(firstClean == [revised, initial] && firstElevated == [elevated])
        precondition(secondClean == [latest] && secondElevated.isEmpty)
        for badSource in [try other.versions()[0], revised, note.audio] {
            do {
                try note.saveEdit("Wrong source", for: badSource, mode: .clean)
                fatalError("Accepted an edit against the wrong source")
            } catch EditError.missingSource {}
        }
        do {
            try note.saveEdit("  \n", for: first, mode: .clean)
            fatalError("Accepted an empty edit")
        } catch EditError.failed {}
        let contents = try note.versions().map { try String(contentsOf: $0, encoding: .utf8) }
        let originals = try note.edits(for: first, mode: .clean).map { try String(contentsOf: $0, encoding: .utf8) }
        precondition(contents == ["Second draft", "First draft"])
        precondition(originals == ["Light edit, again", "Light edit"])
    }

    private static func longTake() async throws {
        let text = (1...5_000).map { "Word \($0)." }.joined(separator: " ")
        let result = try await LocalEdits.edit(text) { part in
            if part.count > 600 { throw EditError.needsSplit }
            return part
        }
        precondition(result.split(whereSeparator: \.isWhitespace) == text.split(whereSeparator: \.isWhitespace))
        let dense = String(repeating: "日本語🏂", count: 800)
        let unicode = try await LocalEdits.edit(dense) { part in
            if part.count > 40 { throw EditError.needsSplit }
            return part
        }
        precondition(unicode.filter { !$0.isWhitespace } == dense)
        do {
            _ = try await LocalEdits.edit(text) { part in
                if part.count > 600 { throw EditError.needsSplit }
                return part.hasSuffix("5000.") ? "" : part
            }
            fatalError("Returned a partial result despite missing tail")
        } catch EditError.failed {}
        let cancelled = Task {
            try await LocalEdits.edit(text) { part in
                withUnsafeCurrentTask { $0?.cancel() }
                return part
            }
        }
        do {
            _ = try await cancelled.value
            fatalError("Returned a cancelled edit")
        } catch is CancellationError {}
    }

    private static func smokeTest() async throws {
        if let reason = LocalEdits.unavailableReason { throw EditError.unavailable(reason) }
        let sample = "Um so let's use the robotics workshop to teach people how to build a small robot. We'll need some spare wheels and batteries for the robot kits."
        for mode in EditMode.allCases {
            let result = try await LocalEdits.make(mode, text: sample)
            precondition(result.localizedCaseInsensitiveContains("robot"))
            print("PASS on-device \(mode.rawValue)")
        }
        let title = await LocalEdits.title(for: sample)
        precondition(title?.localizedCaseInsensitiveContains("robot") == true)
        print("PASS on-device title")
    }
}
