import SwiftUI
import UIKit

@main struct CantripApp: App {
    @UIApplicationDelegateAdaptor(PhoneDelegate.self) private var phone

    init() {
        Manaburn.register()
        TranscriptionQueue.shared.session = { Account.shared.session }
        TranscriptionQueue.shared.closed = { UIApplication.shared.applicationState == .background }
        TranscriptionQueue.shared.changed = { Courier.shared.changed() }
        TranscriptionQueue.shared.clean = { Notebook.shared.cleanNew($0, left: $1) }
        #if DEBUG && targetEnvironment(simulator)
        if CommandLine.arguments.contains("--sample-notes") { SampleNotes.install() }
        #endif
    }

    var body: some Scene {
        WindowGroup {
            Group {
                #if DEBUG && targetEnvironment(simulator)
                if CommandLine.arguments.contains("--sample-meter") {
                    SampleMeter().preferredColorScheme(CommandLine.arguments.contains("--preview-dark") ? .dark : nil)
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
    private let account = Account.shared
    @State private var selectedShared: String?
    @ObservedObject private var recorder = Recorder.shared
    @ObservedObject private var queue = TranscriptionQueue.shared
    @ObservedObject private var book = Notebook.shared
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

    private var hasNotes: Bool { !recorder.notes.isEmpty || !account.notes.isEmpty }

    var body: some View {
        let key = IndexKey(takes: recorder.notes, transcripts: queue.revision, changes: book.revision, link: folder.revision)
        NavigationStack {
            Group {
                if recorder.recording {
                    GeometryReader { bounds in
                        ScrollView {
                            capture.padding(.horizontal, 20)
                                .frame(minHeight: bounds.size.height)
                        }
                        .scrollBounceBehavior(.basedOnSize)
                    }
                } else {
                    List {
                        if !showSearch {
                            capture
                                .listRowBackground(Color.clear)
                                .listRowInsets(EdgeInsets())
                        }
                        if showSearch {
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
                        if hasNotes || showSearch { library }
                    }
                    .scrollDismissesKeyboard(.interactively)
                    .scrollContentBackground(.hidden)
                }
            }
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
                if !recorder.recording && (hasNotes || showSearch) {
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
        .sheet(isPresented: Binding(get: { selectedShared != nil }, set: { if !$0 { selectedShared = nil } })) {
            if let note = account.notes.first(where: { $0.id == selectedShared }) {
                SharedNoteView(account: account, note: note)
            }
        }
        .onChange(of: account.notes.isEmpty) { _, empty in if empty { selectedShared = nil } }
        .sheet(isPresented: $showConnections) { Connections(folder: folder) }
        .onChange(of: phase, initial: true) { _, phase in
            if phase == .active {
                Courier.shared.opened()
                Task.detached(priority: .utility) { Wakeups.allowLockedKeys() }
                if !recorder.recording { Account.shared.start() }
                recorder.reload()
                queue.resume(recorder.notes)
                folder.revision += 1
            }
        }
        .onChange(of: account.loaded) { _, loaded in if loaded { queue.resume(recorder.notes) } }
        .onChange(of: recorder.recording) { _, active in
            if active { closeSearch(); showConnections = false; selectedShared = nil }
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

    private var capture: some View {
        CapturePanel(
            seconds: recorder.recording ? recorder.seconds : nil,
            level: 0, source: recorder.recording ? recorder.source : "",
            noSound: recorder.noSound, asking: recorder.asking, message: recorder.message, linked: folder.enabled,
            syncing: account.enrolled && account.send != "off", paired: account.paired || !account.notes.isEmpty,
            meter: recorder.meter, saving: recorder.asking && recorder.activeID != nil,
            resting: showConnections || recorder.open != nil || selectedShared != nil
        ) {
            if recorder.recording { recorder.stop() }
            else { Task { await recorder.start() } }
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

    private enum Row: Identifiable {
        case local(Take), shared(SharedNote)
        var date: Date {
            switch self { case .local(let note): note.created; case .shared(let note): note.date }
        }
        var id: String {
            switch self { case .local(let note): note.id.lastPathComponent; case .shared(let note): note.id }
        }
    }

    private var library: some View {
        let local = recorder.notes.filter { term.isEmpty || results.contains($0.id) }.map(Row.local)
        let shared = account.notes.filter { $0.matches(term) }.map(Row.shared)
        let visible = (local + shared).sorted { $0.date > $1.date }
        let bytes = book.entries.values.reduce(Int64(0)) { $0 + $1.bytes }
        return Section {
            if !term.isEmpty && searching {
                ProgressView("Searching…").listRowBackground(Color.clear)
            } else if visible.isEmpty {
                Text("No notes match this search.").foregroundStyle(Color.muted)
                    .listRowBackground(Color.clear)
            } else {
                ForEach(visible) { row in
                    Button {
                        switch row {
                        case .local(let note): recorder.open = note
                        case .shared(let note): selectedShared = note.id
                        }
                    } label: {
                        switch row {
                        case .local(let note):
                            NoteRow(title: book.entries[note.id]?.title ?? "Voice note", date: note.created,
                                    length: book.entries[note.id]?.length, interrupted: !note.complete,
                                    status: status(note), busy: queue.isBusy(note) || book.edit[note.id]?.running == true)
                        case .shared(let note):
                            NoteRow(title: note.title, date: note.date, length: "Shared", interrupted: false,
                                    status: nil, busy: false)
                        }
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
