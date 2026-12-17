import SwiftUI
import UIKit

@main struct CantripApp: App {
    init() {
        Manaburn.register()
        #if DEBUG && targetEnvironment(simulator)
        if CommandLine.arguments.contains("--sample-notes") { SampleNotes.install() }
        #endif
    }

    var body: some Scene {
        WindowGroup {
            Group {
                #if DEBUG && targetEnvironment(simulator)
                if CommandLine.arguments.contains("--sample-meter") {
                    SampleMeter()
                } else {
                    NotesView().preferredColorScheme(CommandLine.arguments.contains("--preview-dark") ? .dark : nil)
                }
                #else
                NotesView()
                #endif
            }.font(.copy).tint(.cantrip)
        }
    }
}

private struct NotesView: View {
    @Environment(\.scenePhase) private var phase
    @ObservedObject private var recorder = Recorder.shared
    @ObservedObject private var queue = TranscriptionQueue.shared
    @StateObject private var book = Notebook()
    @StateObject private var folder = FolderLink()
    @State private var showConnections = false
    @State private var query = ""
    @State private var results = Set<URL>()
    @State private var showSearch = false
    @State private var searching = false
    @FocusState private var focused: Bool

    private var term: String { query.trimmingCharacters(in: .whitespacesAndNewlines) }

    private struct IndexKey: Equatable {
        var takes: [Take]
        var transcripts: Int
        var changes: Int
        var link: Int
    }

    var body: some View {
        let key = IndexKey(takes: recorder.notes, transcripts: queue.revision, changes: book.revision, link: folder.revision)
        NavigationStack {
            List {
                if !showSearch || recorder.recording {
                    CapturePanel(
                        seconds: recorder.recording ? recorder.seconds : nil,
                        level: 0, source: recorder.recording ? recorder.source : "",
                        noSound: recorder.noSound, asking: recorder.asking, message: recorder.message, linked: folder.enabled,
                        meter: recorder.meter, saving: recorder.asking && recorder.activeID != nil
                    ) {
                        if recorder.recording { recorder.stop() }
                        else { Task { await recorder.start() } }
                    }
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets())
                }
                if showSearch && !recorder.recording {
                    HStack {
                        Image(systemName: "magnifyingglass").foregroundStyle(Color.muted)
                        TextField("Search titles and transcripts", text: $query)
                            .focused($focused).submitLabel(.search)
                            .autocorrectionDisabled()
                            .accessibilityIdentifier("note-search")
                        if !query.isEmpty {
                            Button("Clear", systemImage: "xmark.circle.fill") { query = "" }
                                .labelStyle(.iconOnly).buttonStyle(.borderless)
                        }
                    }
                    .listRowBackground(Color.surface)
                }
                if !recorder.recording && !recorder.notes.isEmpty { library }
            }
            .scrollDismissesKeyboard(.interactively)
            .scrollContentBackground(.hidden)
            .background(Color.canvas)
            .navigationTitle("Cantrip").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if !recorder.recording && !showSearch {
                    ToolbarItem(placement: .topBarLeading) {
                        Button("Connections", systemImage: "person.crop.circle") { showConnections = true }
                    }
                }
                ToolbarItem(placement: .principal) {
                    HStack(spacing: 6) {
                        Image(uiImage: Manaburn.mark).renderingMode(.template)
                            .resizable().scaledToFit().frame(width: 23, height: 23)
                            .foregroundStyle(Color(uiColor: Manaburn.accent))
                            .accessibilityHidden(true)
                        Text("Cantrip").font(.custom(Manaburn.display, size: 27, relativeTo: .headline))
                            .dynamicTypeSize(...DynamicTypeSize.xLarge)
                    }.accessibilityAddTraits(.isHeader)
                }
                if !recorder.recording && (!recorder.notes.isEmpty || showSearch) {
                    ToolbarItem(placement: .topBarTrailing) {
                        if showSearch {
                            Button("Done") { closeSearch() }
                        } else {
                            Button("Search notes", systemImage: "magnifyingglass") {
                                showSearch = true
                                focused = true
                            }
                        }
                    }
                }
            }
            .navigationDestination(item: $recorder.open) { note in
                NoteView(note: note, book: book)
            }
        }
        .sheet(isPresented: $showConnections) { Connections(folder: folder) }
        .onChange(of: phase, initial: true) { _, phase in
            if phase == .active {
                if !recorder.recording { Account.shared.start() }
                recorder.reload()
                queue.resume(recorder.notes)
                folder.revision += 1
            } else if phase == .background { Account.shared.suspend() }
        }
        .onChange(of: recorder.recording) { _, active in
            if active { closeSearch(); showConnections = false }
        }
        .onChange(of: recorder.noSound) { _, silent in
            if silent { AccessibilityNotification.Announcement("No sound detected. Check the microphone.").post() }
        }
        .task(id: key) {
            if folder.enabled { folder.update(key.takes) }
            let before = book.titleRevision
            await book.refresh(key.takes)
            if !Task.isCancelled && book.titleRevision != before { folder.update(key.takes) }
            if !Task.isCancelled && !recorder.recording && phase == .active { Account.shared.start() }
        }
        .task(id: SearchKey(query: term, notes: recorder.notes, titles: book.entries.mapValues(\.title),
                            changes: book.revision, transcripts: queue.revision)) {
            guard !term.isEmpty else { results = []; searching = false; return }
            searching = true
            do { try await Task.sleep(for: .milliseconds(160)) } catch { return }
            let matches = await book.find(term, in: recorder.notes)
            guard !Task.isCancelled else { return }
            results = matches
            searching = false
        }
    }

    private func closeSearch() {
        query = ""
        showSearch = false
        focused = false
    }

    private struct SearchKey: Equatable {
        var query: String
        var notes: [Take]
        var titles: [URL: String]
        var changes: Int
        var transcripts: Int
    }

    private var library: some View {
        let visible = recorder.notes.filter { term.isEmpty || results.contains($0.id) }
        let bytes = book.entries.values.reduce(Int64(0)) { $0 + $1.bytes }
        return Section {
            if !term.isEmpty && searching {
                ProgressView("Searching…").listRowBackground(Color.clear)
            } else if visible.isEmpty {
                Text("No notes match this search.").foregroundStyle(Color.muted)
                    .listRowBackground(Color.clear)
            } else {
                ForEach(visible) { note in
                    Button { recorder.open = note } label: {
                        NoteRow(title: book.entries[note.id]?.title ?? "Voice note", date: note.created,
                                length: book.entries[note.id]?.length, interrupted: !note.complete,
                                status: status(note), busy: queue.isBusy(note) || book.edit[note.id]?.running == true)
                    }
                    .buttonStyle(.plain)
                    .listRowBackground(Color.surface)
                    .disabled(recorder.asking)
                }
            }
        } header: {
            HStack(alignment: .firstTextBaseline) {
                Text(term.isEmpty ? "Voice notes" : "Results").font(.heading).foregroundStyle(Color.ink)
                Spacer()
                if bytes > 0 && term.isEmpty {
                    Text(bytes.formatted(.byteCount(style: .file)))
                        .font(.metadata).foregroundStyle(Color.muted)
                }
            }.textCase(nil)
        }
    }

    private func status(_ note: Take) -> String? {
        if queue.unsaved[note.id] != nil { return "Unsaved transcript" }
        if let job = book.edit[note.id] {
            if job.unsaved != nil { return "Unsaved edit" }
            return job.running ? "Editing…" : "Edit failed · Retry"
        }
        return queue.status(note)
    }
}
