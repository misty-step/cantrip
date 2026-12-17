import Combine
import Foundation

@MainActor final class FolderLink: ObservableObject {
    @Published private(set) var enabled = false
    @Published private(set) var working = false
    @Published var message: String?
    @Published var revision = 0
    private var current: Task<Void, Never>?
    private var generation = 0
    private let bookmark = URL.applicationSupportDirectory.appending(path: "Folder.bookmark")

    init() {
        enabled = FileManager.default.fileExists(atPath: bookmark.path)
    }

    func connect(_ folder: URL) {
        guard folder.startAccessingSecurityScopedResource() else {
            message = "Can’t access that folder. Choose a writable folder in Files."
            return
        }
        defer { folder.stopAccessingSecurityScopedResource() }
        do {
            let data = try folder.bookmarkData(options: .minimalBookmark, includingResourceValuesForKeys: nil,
                                               relativeTo: nil)
            try FileManager.default.createDirectory(at: URL.applicationSupportDirectory,
                                                    withIntermediateDirectories: true)
            try data.write(to: bookmark, options: [.atomic, .completeFileProtection])
            var values = URLResourceValues()
            values.isExcludedFromBackup = true
            var location = bookmark
            try location.setResourceValues(values)
            enabled = true
            revision += 1
        } catch {
            try? FileManager.default.removeItem(at: bookmark)
            message = "Couldn’t save access. Choose a different folder in Files."
        }
    }

    func disconnect() {
        generation += 1
        current?.cancel()
        working = false
        do {
            try FileManager.default.removeItem(at: bookmark)
            enabled = false
            message = "Disconnected. Copies in Files stay there."
        } catch { message = "Couldn’t disconnect. Unlock your iPhone and retry." }
    }

    func update(_ notes: [Take], restore: Bool = false) {
        guard enabled else { return }
        generation += 1
        let id = generation
        let previous = current
        previous?.cancel()
        working = true
        message = nil
        current = Task { [bookmark] in
            await previous?.value
            guard !Task.isCancelled else { return }
            let job = Task.detached(priority: .utility) {
                try Self.transfer(bookmark, notes: notes, restore: restore)
            }
            let result = await withTaskCancellationHandler { await job.result } onCancel: { job.cancel() }
            guard generation == id else { return }
            working = false
            switch result {
            case .success(let count):
                message = restore ? "Restored \(count) new notes." : "Copied to Files. Your storage provider handles uploads."
            case .failure:
                message = "Some notes couldn’t be copied. Check folder access and storage, then retry."
            }
            if restore {
                Recorder.shared.reload()
                TranscriptionQueue.shared.resume(Recorder.shared.notes)
            }
        }
    }

    private nonisolated static func transfer(_ bookmark: URL, notes: [Take], restore: Bool) throws -> Int {
        var stale = false
        let folder = try URL(resolvingBookmarkData: Data(contentsOf: bookmark), options: [],
                             relativeTo: nil, bookmarkDataIsStale: &stale)
        guard !stale, folder.startAccessingSecurityScopedResource() else { throw FolderArchive.Issue.invalid }
        defer { folder.stopAccessingSecurityScopedResource() }
        var coordinationError: NSError?
        var count = 0
        var failed = false
        // Restrict all work to Cantrip's own subdirectory of the chosen folder.
        NSFileCoordinator().coordinate(writingItemAt: folder, options: .forMerging, error: &coordinationError) { url in
            do {
                try Task.checkCancellation()
                let destination = url.appending(path: "Cantrip", directoryHint: .isDirectory)
                try FolderArchive.directory(destination)
                if restore {
                    let root = URL.applicationSupportDirectory.appending(path: "Takes", directoryHint: .isDirectory)
                    for entry in try FileManager.default.contentsOfDirectory(at: destination, includingPropertiesForKeys: nil) {
                        try Task.checkCancellation()
                        do { if try FolderArchive.restore(entry, in: root) { count += 1 } }
                        catch { failed = true }
                    }
                } else {
                    for note in notes where note.complete {
                        try Task.checkCancellation()
                        do { try FolderArchive.publish(note, to: destination) }
                        catch { failed = true }
                    }
                }
            } catch { failed = true }
        }
        try Task.checkCancellation()
        guard coordinationError == nil, !failed else { throw FolderArchive.Issue.invalid }
        return count
    }
}
