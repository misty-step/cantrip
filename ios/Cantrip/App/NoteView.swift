import AVFAudio
import SwiftUI
import UIKit

struct NoteView: View {
    let note: Take
    @ObservedObject var book: Notebook
    @ObservedObject private var recorder = Recorder.shared
    @ObservedObject private var queue = TranscriptionQueue.shared
    private let account = Account.shared
    // Not private: before Swift 6.4 that would make this view's initializer private too.
    var inference = InferencePreferences()
    @State private var providers = Provider.connected
    @State private var upload: Provider?
    @State private var pendingEdit: EditRequest?

    private struct EditRequest {
        let noteID: URL
        let source: URL
        let mode: EditMode
        let model: CloudEditModel
    }

    private var canRequestEdit: Bool {
        guard !inference.localOnly else { return false }
        #if DEBUG && targetEnvironment(simulator)
        if CommandLine.arguments.contains("--sample-openrouter") { return true }
        #endif
        return providers.contains(.router)
    }
    @State private var source: URL?
    @State private var versions = [URL]()
    @State private var raw: URL?
    @State private var mode: EditMode?
    @State private var files = [URL]()
    @State private var file: URL?
    @State private var text = ""
    @State private var message: String?
    @State private var draft = ""
    @State private var renaming = false
    @State private var deleting = false

    private var summary: NoteSummary? { book.entries[note.id] }
    private var job: Notebook.Edit? { book.edit[note.id] }
    private var activeJob: Notebook.Edit? {
        guard let job, job.source == raw, job.mode == mode else { return nil }
        return job
    }
    private var unsaved: String? { queue.unsaved[note.id] ?? activeJob?.unsaved }
    private var words: String { unsaved ?? text }
    private var busy: Bool { queue.isBusy(note) || book.protected(note) || queue.unsaved[note.id] != nil }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 20) {
                heading
                audio
                if let message {
                    Text(message).font(.detail).foregroundStyle(Color.cantrip)
                        .accessibilityAddTraits(.updatesFrequently)
                }
                Divider()
                transcription
            }
            .buttonStyle(CantripButton())
            .foregroundStyle(Color.ink)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(20)
        }
        .background(Color.canvas)
        .onChange(of: account.keys) { _, _ in providers = Provider.connected }
        .navigationTitle("Voice note").navigationBarTitleDisplayMode(.inline)
        .toolbar { ToolbarItem(placement: .topBarTrailing) { actions } }
        .alert("Rename note", isPresented: $renaming) {
            TextField("Title", text: $draft)
            Button("Cancel", role: .cancel) {}
            Button("Save") {
                do { try book.rename(note, to: draft) }
                catch { message = "Couldn’t save the title. Check available space." }
            }.disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
        .confirmationDialog("Delete this voice note?", isPresented: $deleting, titleVisibility: .visible) {
            Button("Delete recording and text", role: .destructive) { deleteNote() }
        } message: {
            Text("This deletes the recording, transcripts and edits from this iPhone\(account.enrolled ? " and its copy in your account" : ""). Copies in Files stay there.")
        }
        .task {
            loadVersions()
            guard note.hasAudio else { return }
            do { source = try await Task.detached { [note] in try note.playable() }.value }
            catch { message = "Can’t prepare playback. Check storage or share the original." }
        }
        .onChange(of: queue.revision) { _, _ in
            if (try? note.versions()) != versions { loadVersions() }
        }
        .onChange(of: book.revision) { _, _ in
            if let mode, let raw, (try? note.edits(for: raw, mode: mode)) != files {
                loadFiles()
            }
        }
        .onChange(of: mode) { _, _ in message = nil; loadFiles() }
        .onChange(of: activeJob?.error) { _, _ in loadFiles() }
        .onDisappear { recorder.stopPlayback() }
    }

    private var notice: String? {
        guard let file else { return nil }
        if mode != nil { return book.notices[file] }
        return raw == versions.first ? queue.notices[note.id] : nil
    }

    @ViewBuilder private var transcription: some View {
        if queue.unsaved[note.id] != nil {
            Text("Transcript not saved. Copy it before closing Cantrip, or free up space and retry.")
                .font(.detail).foregroundStyle(Color.cantrip)
        } else if let status = queue.status(note) {
            HStack {
                if queue.isBusy(note) { ProgressView() }
                Text(status).font(.detail)
            }
        }
        if queue.unsaved[note.id] != nil {
            Button("Retry save") { queue.retrySave(note) }
        } else if raw != nil {
            versionsBar
            editing
        } else if !queue.isBusy(note), source != nil {
            Button("Transcribe") { queue.enqueue(note) }
                .buttonStyle(CantripButton(primary: true))
            Text("Apple Speech processes audio on this iPhone. It may need to download a language.")
                .font(.detail).foregroundStyle(Color.muted)
        }
        if let notice {
            Text(notice).font(.detail).foregroundStyle(Color.muted)
        }
        if !words.isEmpty {
            delivery
            Text(words).lineSpacing(5).textSelection(.enabled)
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityIdentifier("note-text")
        }
        if raw != nil && source != nil && queue.status(note) != nil && !busy {
            Button("Retry transcription") { queue.enqueue(note) }
        }
    }

    private var heading: some View {
        VStack(alignment: .leading, spacing: 7) {
            Text(summary?.title ?? "Voice note").font(.heading).accessibilityAddTraits(.isHeader)
            let stamp = note.created.formatted(date: .abbreviated, time: .shortened)
            Text(summary?.length.map { "\(stamp)  ·  \($0)" } ?? stamp)
                .font(.metadata).foregroundStyle(Color.muted)
            if !note.hasAudio {
                Label("Recording unavailable. Saved text is still here.", systemImage: "exclamationmark.triangle")
                    .font(.detail).foregroundStyle(Color.cantrip)
            } else if !note.complete {
                Label(note.warning, systemImage: "exclamationmark.triangle")
                    .font(.detail).foregroundStyle(Color.cantrip)
            }
        }
    }

    private var audio: some View {
        HStack {
            if let source {
                Button {
                    if recorder.playback != nil { recorder.stopPlayback(); return }
                    Task {
                        do { try await recorder.play(source) }
                        catch { message = "Can’t play this audio. You can still share it." }
                    }
                } label: {
                    Label(recorder.playback == nil ? "Play" : "Stop",
                          systemImage: recorder.playback == nil ? "play.fill" : "stop.fill")
                }.disabled(recorder.recording || recorder.asking)
            }
            if note.hasAudio {
                ShareLink(item: source ?? note.audio, subject: Text("Cantrip recording")) {
                    Label("Share WAV", systemImage: "square.and.arrow.up")
                }
            }
        }
        .confirmationDialog("Send this recording to \(upload?.rawValue ?? "the cloud")?",
                            isPresented: Binding(get: { upload != nil }, set: { if !$0 { upload = nil } }),
                            titleVisibility: .visible, presenting: upload) { provider in
            Button("Send audio to \(provider.rawValue)") { queue.enqueue(note, provider: provider) }
        } message: { _ in
            Text("This sends the recording and your vocabulary for transcription once. If it fails, Cantrip tries Apple Speech.")
        }
    }

    private var actions: some View {
        Menu {
            Button("Rename", systemImage: "pencil") { draft = summary?.title ?? ""; renaming = true }
            if raw != nil, source != nil {
                Button("Transcribe again", systemImage: "waveform") { queue.enqueue(note) }
                    .disabled(busy)
            }
            if !inference.localOnly, source != nil, providers.contains(.gemini) {
                Button("Transcribe with Gemini", systemImage: "cloud") {
                    upload = .gemini
                }.disabled(busy)
            }
            if let summary {
                Text(summary.bytes.formatted(.byteCount(style: .file)) + " on this iPhone")
            }
            Button("Delete note", systemImage: "trash", role: .destructive) { deleting = true }
                .disabled(busy)
        } label: {
            Label("Note options", systemImage: "ellipsis")
        }
    }

    @ViewBuilder private var versionsBar: some View {
        if versions.count > 1 {
            Picker("Transcript", selection: Binding(
                get: { raw }, set: { raw = $0; mode = nil; loadFiles() }
            )) {
                ForEach(versions.indices, id: \.self) { index in
                    Text("Transcript \(versions.count - index)").tag(Optional(versions[index]))
                }
            }
        }
        Picker("Text version", selection: $mode) {
            Text("Raw").tag(EditMode?.none)
            Text("Clean").tag(EditMode?.some(.clean))
            Text("Elevate").tag(EditMode?.some(.elevate))
        }.pickerStyle(.segmented)
        if files.count > 1 {
            Picker("Edit", selection: $file) {
                ForEach(files.indices, id: \.self) { index in
                    Text("Edit \(files.count - index)").tag(Optional(files[index]))
                }
            }.onChange(of: file) { _, _ in read() }
        }
    }

    @ViewBuilder private var editing: some View {
        if let mode, let raw {
            if let job = activeJob, job.running {
                ProgressView(job.provider.map { "Editing with \($0.rawValue)…" } ?? "Editing on this iPhone…")
            } else if let job = activeJob, job.unsaved != nil {
                Text(job.error ?? "Edit not saved.").font(.detail).foregroundStyle(Color.cantrip)
                Button("Retry save") { book.retrySave(note) }
            } else {
                if let error = activeJob?.error {
                    Text(error).font(.detail).foregroundStyle(Color.cantrip)
                }
                if let reason = LocalEdits.unavailableReason {
                    if files.isEmpty && !canRequestEdit { Text(reason).font(.detail).foregroundStyle(Color.muted) }
                } else {
                    if files.isEmpty {
                        Text(mode == .clean ? "Remove filler words and repetitions. Keep your phrasing."
                                           : "Reshape the transcript into polished prose in your voice.")
                            .font(.detail).foregroundStyle(Color.muted)
                    }
                    let action = mode == .clean ? "Clean up" : "Elevate"
                    Button(files.isEmpty ? action : "Edit again") {
                        message = nil
                        book.generate(mode, note: note, source: raw)
                    }
                    .buttonStyle(CantripButton(primary: files.isEmpty))
                    .disabled(busy)
                }
                if canRequestEdit {
                    Button("Send transcript to OpenRouter", systemImage: "cloud") {
                        pendingEdit = EditRequest(noteID: note.id, source: raw, mode: mode,
                                                  model: inference.model(for: mode))
                    }
                    .disabled(busy)
                    .alert("Send this transcript to OpenRouter?",
                        isPresented: Binding(get: { pendingEdit != nil }, set: { if !$0 { pendingEdit = nil } }),
                        presenting: pendingEdit
                    ) { request in
                        Button("Send text once") { confirmEdit(request) }
                        Button("Cancel", role: .cancel) { pendingEdit = nil }
                    } message: { request in
                        Text("\(request.mode.rawValue.capitalized) uses \(request.model.label). OpenRouter and the host it selects receive the selected raw transcript, your vocabulary and editing instructions. Audio stays out of this request. Fees and provider retention policies apply.")
                    }
                }
            }
        }
        if let job, activeJob == nil, job.running || job.unsaved != nil {
            Button(job.running ? "View edit in progress" : "View unsaved edit") {
                raw = job.source
                mode = job.mode
                loadFiles()
            }
        }
    }

    @ViewBuilder private var delivery: some View {
        HStack {
            Button {
                UIPasteboard.general.setItems([["public.utf8-plain-text": words]], options: [.localOnly: true])
                message = "Copied on this iPhone."
                AccessibilityNotification.Announcement("Copied").post()
            } label: { Label("Copy", systemImage: "doc.on.doc") }
                .buttonStyle(CantripButton(primary: true))
            ShareLink(item: words) { Label("Share", systemImage: "square.and.arrow.up") }
        }
        #if CANTRIP_KEYBOARD
        Button("Send to keyboard") {
            do {
                guard let group = Transfer.container else { throw NoteError.unavailable }
                try Transfer.offer(words, in: group)
                message = "Switch to the Cantrip keyboard and tap Insert within two minutes."
            } catch { message = "Can’t reach the keyboard. Copy the text instead." }
        }
        #endif
    }

    private func confirmEdit(_ request: EditRequest) {
        pendingEdit = nil
        guard !busy, request.noteID == note.id, request.source == raw, request.mode == mode,
              canRequestEdit, request.model == inference.model(for: request.mode) else {
            message = "The selection or connection changed. Review the transcript and try again."
            return
        }
        #if DEBUG && targetEnvironment(simulator)
        if CommandLine.arguments.contains("--sample-openrouter") {
            message = "Simulated approval for \(request.model.rawValue)"
            return
        }
        #endif
        message = nil
        book.generate(request.mode, note: note, source: request.source, cloudModel: request.model)
    }

    private func deleteNote() {
        guard !busy, recorder.activeID != note.id else { return }
        do {
            recorder.stopPlayback()
            try note.deleteConfirmed(in: URL.applicationSupportDirectory.appending(path: "Takes", directoryHint: .isDirectory))
            account.forget(note.folder.lastPathComponent)
            queue.forget(note)
            book.forget(note)
            recorder.open = nil
            recorder.reload()
        } catch { message = "Couldn’t delete the note. Try again." }
    }

    private func loadVersions() {
        do {
            versions = try note.versions()
            raw = job?.source ?? versions.first
            let cleaned = try raw.map { try note.edits(for: $0, mode: .clean) } ?? []
            mode = job?.mode ?? (inference.cleaning && !cleaned.isEmpty ? .clean : nil)
            loadFiles()
        } catch { message = "Can’t list saved transcripts." }
    }

    private func loadFiles() {
        files = []
        if let mode, let raw {
            do { files = try note.edits(for: raw, mode: mode) }
            catch { message = "Can’t list saved edits." }
        }
        // Below the reason an edit failed, keep the transcript readable.
        file = files.first ?? (mode == nil || activeJob?.error != nil ? raw : nil)
        read()
    }

    private func read() {
        text = ""
        guard let file else { return }
        do { text = try String(contentsOf: file, encoding: .utf8) }
        catch { message = "Can’t read this version. Try another one or export the recording." }
    }
}
