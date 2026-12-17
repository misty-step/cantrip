import SwiftUI
import UniformTypeIdentifiers

struct Connections: View {
    @ObservedObject var folder: FolderLink
    @ObservedObject private var recorder = Recorder.shared
    @Environment(\.dismiss) private var dismiss
    @State private var picking = false
    @State private var confirm = false
    @State private var selection: URL?
    @State private var connected = Provider.connected
    @State private var editing: Provider?
    @State private var key = ""
    @State private var error: String?

    var body: some View {
        NavigationStack {
            List {
                Section {
                    Label("Apple Speech", systemImage: "waveform")
                    Label("Apple Intelligence", systemImage: "text.badge.star")
                    if let reason = LocalEdits.unavailableReason {
                        Text(reason).font(.detail).foregroundStyle(Color.muted)
                    }
                } header: {
                    Text("On this iPhone").font(.heading)
                } footer: {
                    Text("New recordings transcribe here. Clean and Elevate use Apple Intelligence when available.")
                }.listRowBackground(Color.surface)
                Section {
                    ForEach(Provider.allCases) { provider in
                        Button {
                            key = ""
                            error = nil
                            editing = provider
                        } label: {
                            HStack {
                                Text(provider.rawValue).foregroundStyle(Color.ink)
                                Spacer()
                                Text(connected.contains(provider) ? "Key saved" : "Add key")
                                    .foregroundStyle(Color.cantrip)
                                Image(systemName: "chevron.right").font(.caption)
                            }
                        }
                    }
                } header: {
                    Text("Cloud models").font(.heading)
                } footer: {
                    Text("Use your own key. Send one recording for transcription or just the words for editing. Choose each time in a note. Provider fees may apply.")
                }.listRowBackground(Color.surface)
                Section {
                    if folder.enabled {
                        if folder.working { ProgressView("Copying notes…") }
                        Button("Copy now") { folder.update(recorder.notes) }.disabled(folder.working)
                        Button("Restore missing notes") { folder.update(recorder.notes, restore: true) }
                            .disabled(folder.working)
                        Button("Disconnect folder", role: .destructive) { folder.disconnect() }
                    } else {
                        Button("Choose a folder", systemImage: "folder.badge.plus") { picking = true }
                    }
                    if let message = folder.message {
                        Text(message).font(.detail).foregroundStyle(Color.muted)
                    }
                } header: {
                    Text("Copies in Files").font(.heading)
                } footer: {
                    Text("Use a private folder in iCloud Drive or another account in Files. Cantrip copies completed recordings, titles and text versions while open. Restore adds missing notes. Deletions stay local.")
                }.listRowBackground(Color.surface)
            }
            .font(.copy).foregroundStyle(Color.ink)
            .headerProminence(.increased).textCase(nil)
            .scrollContentBackground(.hidden).background(Color.canvas)
            .navigationTitle("Connections").navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("Done") { dismiss() } }
            .sheet(item: $editing, onDismiss: { key = "" }) { provider in
                credentials(provider).presentationDetents([.medium, .large])
            }
            .fileImporter(isPresented: $picking, allowedContentTypes: [.folder]) { result in
                do { selection = try result.get(); confirm = true }
                catch { folder.message = "Can’t open this folder. Try again in Files." }
            }
            .confirmationDialog("Copy your library to \(selection?.lastPathComponent ?? "Files")?",
                                isPresented: $confirm, titleVisibility: .visible) {
                Button("Copy existing and future notes") {
                    if let selection { folder.connect(selection) }
                    selection = nil
                }
                Button("Cancel", role: .cancel) { selection = nil }
            } message: {
                Text("Anyone with access can read the text and play the recordings. Your storage provider may upload them. Disconnecting leaves existing copies in place.")
            }
        }
    }

    private func credentials(_ provider: Provider) -> some View {
        NavigationStack {
            Form {
                Section {
                    SecureField("API key", text: $key)
                        .textInputAutocapitalization(.never).autocorrectionDisabled()
                    Button(connected.contains(provider) ? "Replace key" : "Save key") {
                        save(provider, value: key)
                    }.disabled(key.isEmpty)
                    if connected.contains(provider) {
                        Button("Remove key", role: .destructive) { save(provider, value: nil) }
                    }
                    if let error { Text(error).font(.detail).foregroundStyle(Color.cantrip) }
                } footer: {
                    Text("Keys stay in this iPhone’s Keychain. Saving a key sends nothing. Cantrip tries the on-device model if a request fails.")
                }.listRowBackground(Color.surface)
            }
            .font(.copy).scrollContentBackground(.hidden).background(Color.canvas)
            .navigationTitle(provider.rawValue).navigationBarTitleDisplayMode(.inline)
            .toolbar { Button("Cancel") { editing = nil } }
        }
    }

    private func save(_ provider: Provider, value: String?) {
        do {
            try provider.updateKey(value)
            connected = Provider.connected
            editing = nil
        } catch {
            self.error = "Couldn’t update Keychain. Check the key and try again."
        }
    }
}
