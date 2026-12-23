import AVFAudio
import Foundation

/// No inference. A second index is reconstructed entirely from the stored files.
@main @MainActor struct LibraryTests {
    static func main() async throws {
        let root = FileManager.default.temporaryDirectory.appending(path: UUID().uuidString)
        defer { try? FileManager.default.removeItem(at: root) }
        let note = try Take.start(in: root)
        let neighbor = try Take.start(in: root)
        try neighbor.save("Keep this note")
        try neighbor.rename("Another note")
        try note.save("The first day of the market")
        let raw = try note.versions()[0]
        try note.saveEdit("Find the café", for: raw, mode: .clean)
        try note.saveEdit("Meet the florist", for: raw, mode: .elevate)
        try note.save("A newer idea")
        let latest = try note.versions()[0]
        try Data("Old title".utf8).write(to: note.generatedTitle(for: raw))
        precondition(NoteSummary(note).title == "A newer idea")
        // Old or restored generated titles are checked without rewriting any source.
        let subject = note.generatedTitle(for: latest)
        try Data("## **A newer idea**".utf8).write(to: subject)
        precondition(NoteSummary(note).title == "A newer idea")
        let bad = "**El calendario de la próxima semana**"
        try Data(bad.utf8).write(to: subject)
        let fallback = NoteSummary(note)
        precondition(fallback.title == "A newer idea" && !fallback.needsTitle)
        let stored = try String(contentsOf: subject, encoding: .utf8)
        precondition(stored == bad)
        try note.rename("**Mi título**")
        precondition(NoteSummary(note).title == "**Mi título**")
        try note.rename("Saturday")
        try Data("Late automatic title".utf8).write(to: note.generatedTitle(for: latest))
        // A restored backup brings the settings, but not this folder.
        let settings = UserDefaults.standard
        for kept in [false, true] {
            settings.set(true, forKey: Automatic.speechKey)
            Automatic.keepHere(root)
            precondition(settings.bool(forKey: Automatic.speechKey) == kept)
        }
        settings.removeObject(forKey: Automatic.speechKey)
        let all = try Take.list(in: root)
        precondition(all.count == 2, "A missing WAV must never hide existing text")
        let book = Notebook()
        await book.refresh(all)
        precondition(book.entries[note.id]?.title == "Saturday")
        for query in ["Saturday", "FIRST", "cafe", "florist", "newer"] {
            let found = await book.find(query, in: all)
            precondition(found == [note.id])
        }

        // The edit for a new recording reads the newest transcript with the model
        // picked here. Leaving before the reply shows no error and keeps the edit
        // for later. A note that already has it needs no other.
        Provider.replaceShared([:])
        UserDefaults.standard.register(defaults: ["inference.clean": CloudEditModel.terra.rawValue])
        precondition(CloudEditModel.chosen(for: .clean) == .terra)
        try neighbor.save("Keep this newer note")
        let newest = try neighbor.versions()[0]
        let edit = book.cleanNew(neighbor) { true }
        let job = book.edit[neighbor.id]
        precondition(job?.source == newest && job?.mode == .clean && job?.provider == .router)
        let finished = await edit.value
        precondition(!finished && book.edit[neighbor.id] == nil)
        try neighbor.saveEdit("Keep this", for: neighbor.versions()[0], mode: .clean)
        let done = await book.cleanNew(neighbor) { true }.value
        precondition(done && book.edit[neighbor.id] == nil)

        // With a preflight check and regular rename, two saves could both
        // succeed while the second replaced the first. Read every byte back.
        try await withThrowingTaskGroup(of: Void.self) { group in
            for n in 0..<24 {
                group.addTask { try note.save("Raw \(n)") }
                group.addTask { _ = try note.saveEdit("Edited \(n)", for: raw, mode: .clean) }
            }
            try await group.waitForAll()
        }
        let written = Set(try note.versions().map { try String(contentsOf: $0, encoding: .utf8) })
        let edits = Set(try note.edits(for: raw, mode: .clean).map { try String(contentsOf: $0, encoding: .utf8) })
        precondition(written.count == 26 && edits.count == 25)
        for n in 0..<24 {
            precondition(written.contains("Raw \(n)") && edits.contains("Edited \(n)"))
        }
        do {
            try note.deleteConfirmed(in: root.deletingLastPathComponent())
            fatalError("Deleted a note outside the requested root")
        } catch CocoaError.fileWriteNoPermission {}
        try note.deleteConfirmed(in: root)
        let remaining = try Take.list(in: root)
        precondition(remaining.map(\.id) == [neighbor.id])
        print("PASS revision search, rename precedence, missing audio, simultaneous saves and scoped deletion")
    }
}
