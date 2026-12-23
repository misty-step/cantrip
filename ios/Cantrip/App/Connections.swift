import SwiftUI
import UniformTypeIdentifiers

struct InferencePreferences: DynamicProperty {
    @AppStorage(Provider.localOnlyKey) var localOnly = false
    // Empty follows the model chosen on another device.
    @AppStorage("inference.clean") var clean = ""
    @AppStorage("inference.elevate") var elevate = ""

    func model(for mode: EditMode) -> CloudEditModel {
        .resolve(mode == .clean ? clean : elevate, for: mode)
    }
}

struct Connections: View {
    // Not private: before Swift 6.4 that would make this view's initializer private too.
    var inference = InferencePreferences()
    @ObservedObject var folder: FolderLink
    @ObservedObject private var recorder = Recorder.shared
    @Environment(\.dismiss) private var dismiss
    @State private var picking = false
    @State private var confirm = false
    @State private var selection: URL?
    @State private var connected = Provider.local
    private let account = Account.shared
    @State private var editing: Provider?
    @State private var key = ""
    @State private var error: String?

    var body: some View {
        NavigationStack {
            List {
                Section {
                    NavigationLink { AccountView(account: account) } label: {
                        Label("Cantrip account", systemImage: "person.crop.circle")
                            .accessibilityIdentifier("account-link")
                    }.accessibilityIdentifier("account-link")
                } footer: {
                    Text(account.paired ? "Manage your devices, notes, words and shared keys." :
                        "Use the same notes, words and API keys on every device. Optional and end-to-end encrypted.")
                }.listRowBackground(Color.surface)
                Section {
                    NavigationLink { VocabularyView() } label: {
                        Label("Vocabulary", systemImage: "character.book.closed")
                    }.accessibilityIdentifier("vocabulary-link")
                } footer: {
                    Text(account.enrolled ? "Names and terms spelled your way on all your devices." :
                        "Names and terms Cantrip should spell your way.")
                }.listRowBackground(Color.surface)
                Section {
                    Toggle("On-device processing only", isOn: inference.$localOnly)
                        .accessibilityIdentifier("local-only")
                    Label("Apple Speech", systemImage: "waveform")
                    Label("Apple Intelligence", systemImage: "text.badge.star")
                    if let reason = LocalEdits.unavailableReason {
                        Text(reason).font(.detail).foregroundStyle(Color.muted)
                    }
                } header: {
                    Text("On this iPhone").font(.heading)
                } footer: {
                    Text(inference.localOnly
                         ? "New cloud requests are blocked, even with shared keys. Account sync and Files are separate."
                         : "Recordings start with Apple Speech. Local edits use Apple Intelligence when available. Cloud actions ask every time.")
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
                                Text(connected.contains(provider) ? "On iPhone" :
                                     account.keys.contains(provider.rawValue) ? "Shared" : "Add key")
                                    .foregroundStyle(Color.cantrip)
                                Image(systemName: "chevron.right").font(.caption)
                            }
                        }
                    }
                } header: {
                    Text("API keys").font(.heading)
                } footer: {
                    Text("The Gemini key is for Gemini Transcribe 1 audio. Editing uses your OpenRouter key. Provider fees may apply.")
                }.listRowBackground(Color.surface)
                Section {
                    modelPicker("Clean", selection: inference.$clean)
                    modelPicker("Elevate", selection: inference.$elevate)
                } header: {
                    Text("Cloud edits via OpenRouter").font(.heading)
                } footer: {
                    Text("Automatic uses the model from your other devices, or Gemini Helium. Only the selected transcript and editing instructions are sent. Changing a model sends nothing.")
                }.disabled(inference.localOnly).listRowBackground(Color.surface)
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
                Section {
                    NavigationLink {
                        PhonePrivacy()
                    } label: {
                        Label("Privacy policy", systemImage: "hand.raised")
                    }.accessibilityIdentifier("privacy-link")
                }.listRowBackground(Color.surface)
                if let version = Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String,
                   let build = Bundle.main.object(forInfoDictionaryKey: "CFBundleVersion") as? String {
                    Text("Cantrip \(version) (\(build))").font(.metadata)
                        .foregroundStyle(Color.muted).listRowBackground(Color.clear)
                }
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

    private func modelPicker(_ title: String, selection: Binding<String>) -> some View {
        Picker(title, selection: selection) {
            Text("Automatic").tag("")
            ForEach(CloudEditModel.choices, id: \.self) { model in
                Text(model.name ?? model.rawValue).tag(model.rawValue)
            }
        }
        .pickerStyle(.menu)
        .accessibilityIdentifier("model-" + title)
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
                    Text("A key saved in iPhone Keychain takes priority. If you remove it, Cantrip uses the shared key when available.")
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
            connected = Provider.local
            editing = nil
        } catch {
            self.error = "Couldn’t update Keychain. Check the key and try again."
        }
    }
}
