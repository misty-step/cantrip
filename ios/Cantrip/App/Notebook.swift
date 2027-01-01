import Combine
import Foundation

@MainActor final class Notebook: ObservableObject {
    static let shared = Notebook()
    @Published private(set) var entries = [URL: NoteSummary]()
    @Published private(set) var edit = [URL: Edit]()
    @Published private(set) var revision = 0
    private(set) var titleRevision = 0
    @Published private(set) var notices = [URL: String]()
    private var attemptedTitles = Set<URL>()

    struct Edit {
        let source: URL
        let mode: EditMode
        var provider: Provider?
        var notice: String?
        var error: String?
        var unsaved: String?
        var running: Bool { error == nil }
    }

    func refresh(_ notes: [Take]) async {
        let work = Task.detached(priority: .utility) {
            var entries = [URL: NoteSummary]()
            for note in notes {
                if Task.isCancelled { break }
                entries[note.id] = NoteSummary(note)
            }
            return entries
        }
        let read = await withTaskCancellationHandler { await work.value } onCancel: { work.cancel() }
        guard !Task.isCancelled else { return }
        entries = read
        for note in notes {
            guard !Task.isCancelled else { return }
            guard let summary = read[note.id], summary.needsTitle,
                  let source = summary.transcript, attemptedTitles.insert(source).inserted else { continue }
            let text = await Task.detached(priority: .utility) {
                try? String(contentsOf: source, encoding: .utf8)
            }.value
            guard let text, let title = await LocalEdits.title(for: text), !Task.isCancelled else {
                if Task.isCancelled { attemptedTitles.remove(source) }
                continue
            }
            do {
                try Data(title.utf8).write(to: note.generatedTitle(for: source), options: .atomic)
                titleRevision += 1
            } catch { continue }
            if let summary = entries[note.id], summary.transcript == source {
                entries[note.id] = NoteSummary(note)
            }
        }
    }

    func find(_ query: String, in notes: [Take]) async -> Set<URL> {
        let titles = entries.mapValues(\.title)
        let work = Task.detached(priority: .utility) {
            var matches = Set<URL>()
            for note in notes {
                if Task.isCancelled { break }
                if note.matches(query, title: titles[note.id] ?? "") { matches.insert(note.id) }
            }
            return matches
        }
        return await withTaskCancellationHandler { await work.value } onCancel: { work.cancel() }
    }

    func rename(_ note: Take, to title: String) throws {
        try note.rename(title)
        revision += 1
    }

    func protected(_ note: Take) -> Bool {
        edit[note.id]?.running == true || edit[note.id]?.unsaved != nil
    }

    func forget(_ note: Take) {
        edit[note.id] = nil
        entries[note.id] = nil
    }

    /// The edit a person chose for every new recording. False if they left
    /// Cantrip before the reply, so it has to start again.
    func cleanNew(_ note: Take, left: @escaping @MainActor () -> Bool) -> Task<Bool, Never> {
        guard let source = try? note.versions().first,
              (try? note.edits(for: source, mode: .clean))?.isEmpty == true else { return Task { true } }
        return generate(.clean, note: note, source: source, cloudModel: .chosen(for: .clean), left: left)
    }

    // Outlive navigation. Each try always reads the chosen raw revision, even
    // if an earlier edit is on screen or a new transcription finishes meanwhile.
    @discardableResult
    func generate(_ mode: EditMode, note: Take, source: URL, cloudModel: CloudEditModel? = nil,
                  left: (@MainActor () -> Bool)? = nil) -> Task<Bool, Never> {
        guard !protected(note) else { return Task { true } }
        let provider: Provider? = cloudModel == nil ? nil : .router
        let job = Edit(source: source, mode: mode, provider: provider)
        edit[note.id] = job
        #if os(iOS)
        let time = ProcessingTime()
        #endif
        return Task {
            #if os(iOS)
            defer { time.end() }
            #endif
            do {
                let raw = Vocabulary.current.corrected(try String(contentsOf: source, encoding: .utf8))
                let result = try await Processed.run(provider: provider, left: { await left?() ?? false }) { destination in
                    guard let cloudModel else { throw Provider.Failure.unsupported }
                    return try await destination.send(.transcript(raw, mode: mode, model: cloudModel))
                } local: {
                    try await LocalEdits.make(mode, text: raw, spelling: Vocabulary.current.localHint)
                }
                let words = Vocabulary.current.corrected(result.words)
                guard EditMode.keepsNames(words, from: raw, terms: Vocabulary.current.words.map(\.term)) else {
                    throw EditError.changedName
                }
                var completed = job
                completed.notice = result.notice
                await save(completed, words, note: note)
            } catch is CancellationError where left != nil {
                edit[note.id] = nil
                return false
            } catch {
                var failed = job
                failed.error = (error as? EditError)?.errorDescription ?? "Couldn’t edit this version. Your transcript is still here."
                edit[note.id] = failed
            }
            return true
        }
    }

    func retrySave(_ note: Take) {
        guard var job = edit[note.id], let text = job.unsaved, !job.running else { return }
        job.error = nil
        edit[note.id] = job
        Task { await save(job, text, note: note) }
    }

    private func save(_ job: Edit, _ text: String, note: Take) async {
        do {
            let saved = try await Task.detached {
                try note.saveEdit(text, for: job.source, mode: job.mode)
            }.value
            notices[saved] = job.notice
            edit[note.id] = nil
            revision += 1
        } catch {
            var failed = job
            failed.error = "Edit not saved. Copy it before closing Cantrip or free space and retry."
            failed.unsaved = text
            edit[note.id] = failed
        }
    }
}
