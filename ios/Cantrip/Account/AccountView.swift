import SwiftUI

#if os(macOS)
    import CoreImage.CIFilterBuiltins
#endif

struct AccountView: View {
    @ObservedObject var account: Account
    @State private var sharing: String?
    @State private var sendAll = false
    @State private var remove = false
    @State private var destroy = false
    @State private var scanning = false
    @State private var selected: SharedNote?
    #if os(iOS)
        private let other = "Mac"
        private let deleteTitle = "Forget this account on iPhone?"
    #else
        private let other = "iPhone"
        private let deleteTitle = "Delete account and all shared copies?"
    #endif

    var body: some View {
        Form {
            Section {
                if account.linked {
                    status
                } else if account.enrolled {
                    Label("Reconnect to your account", systemImage: "lock.icloud")
                } else if account.scan == nil {
                    intro
                }
                if let scan = account.scan { pairing(scan) }
                if let message = account.busy, !message.isEmpty {
                    HStack {
                        ProgressView().controlSize(.small)
                        Text(message)
                        Spacer()
                        if message == "Sending notes…" || message == "Downloading WAV…" {
                            Button(message == "Sending notes…" ? "Stop sharing" : "Cancel") { account.pause() }
                        }
                    }
                }
                if let issue = account.problem {
                    Label(issue, systemImage: "exclamationmark.triangle").foregroundStyle(.orange)
                        .accessibilityLabel(issue)
                }
                if account.enrolled && account.scan == nil {
                    Button(account.linked ? "Sync now" : "Try again", systemImage: "arrow.triangle.2.circlepath") {
                        account.refresh()
                    }.disabled(account.busy != nil)
                }
            }
            #if os(iOS)
            .listRowBackground(Color.surface)
            #endif
            if account.paired && account.linked {
                credentials
                library
            }
            if !account.notes.isEmpty { incoming }
            if account.enrolled { removal }
        }
        .formStyle(.grouped)
        .navigationTitle("Cantrip account")
        #if os(iOS)
            .scrollContentBackground(.hidden).background(Color.canvas)
            .navigationBarTitleDisplayMode(.inline)
            .sheet(isPresented: $scanning) {
                CameraPairing { code in
                    scanning = false
                    account.join(code)
                }
            }
        #endif
        .onChange(of: account.requestedNote, initial: true) { _, identifier in
            guard let identifier else { return }
            selected = account.notes.first { $0.id == identifier }
            account.requestedNote = nil
        }
        .sheet(item: $selected) { selection in
            if let note = account.notes.first(where: { $0.id == selection.id }) {
                SharedNoteView(account: account, note: note)
            }
        }
        .onChange(of: account.notes.isEmpty) { _, empty in if empty { selected = nil } }
        .confirmationDialog(
            "Share your \(sharing ?? "") key?",
            isPresented: Binding(
                get: { sharing != nil }, set: { if !$0 { sharing = nil } }),
            titleVisibility: .visible, presenting: sharing
        ) { name in
            Button("Share with paired iPhone") { account.share(name, enabled: true) }
        } message: { _ in
            Text(
                "Your phone can use this key and spend its provider balance. Cantrip encrypts it here. Cloud requests still require your choice on the phone."
            )
        }
        .confirmationDialog("Send existing and future notes?", isPresented: $sendAll, titleVisibility: .visible) {
            Button("Include all completed notes") { account.upload(since: .distantPast) }
        } message: {
            Text("This includes original audio and text. Removing a local note won’t delete its account copy.")
        }
        .confirmationDialog("Disconnect iPhone?", isPresented: $remove, titleVisibility: .visible) {
            Button("Disconnect iPhone", role: .destructive) { account.disconnect(.removePhone) }
        } message: {
            Text(
                "Stops future access and removes shared keys. Account notes and downloaded copies remain. Rotate exposed keys with your providers."
            )
        }
        .confirmationDialog(deleteTitle, isPresented: $destroy, titleVisibility: .visible) {
            #if os(macOS)
                Button("Delete account", role: .destructive) { account.disconnect(.destroy) }
            #else
                Button("Forget on this phone", role: .destructive) { account.disconnect(.forget) }
            #endif
        } message: {
            #if os(macOS)
                Text(
                    "This removes notes and keys from the sync service. Local recordings and downloaded copies remain. This can’t be undone."
                )
            #else
                Text(
                    "Removes access on this iPhone. Disconnect it on your Mac to revoke access there. Your recordings stay on this phone."
                )
            #endif
        }
        .onAppear { account.start() }
    }

    private var pairingSignal: some View {
        HStack(spacing: 8) {
            Image(systemName: "laptopcomputer").font(.title)
            ParticleSignal(time: nil, level: 0, silent: false).frame(height: 60)
            Image(systemName: "iphone").font(.title)
        }.accessibilityHidden(true)
    }

    private var intro: some View {
        VStack(alignment: .leading, spacing: 12) {
            #if os(macOS)
                pairingSignal
                Text("Pair your iPhone").font(.system(.largeTitle, design: .serif))
                Text("Choose which API keys and notes to share. Cantrip encrypts them before they leave this Mac.")
                .fixedSize(horizontal: false, vertical: true)
                Button("Create Cantrip account") { account.create() }.buttonStyle(.borderedProminent)
                    .controlSize(.large)
                Text("Private beta · 1 GB · No email or password")
                    .font(.headline)
                Text("Keep this Mac. It holds your account key and there’s no password reset.")
                    .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            #else
                VStack(spacing: 16) {
                    pairingSignal
                    Text("Pair with your Mac").font(.heading)
                    Text("Use the same API keys on both devices and read your Mac dictations here.")
                        .font(.copy).multilineTextAlignment(.center)
                    Divider()
                    VStack(alignment: .leading, spacing: 12) {
                        Label("Open General → Account on your Mac. Choose Pair iPhone.", systemImage: "1.circle")
                        Label("Scan the code, then check that both screens match.", systemImage: "2.circle")
                    }.font(.copy)
                    Button("Scan Mac code", systemImage: "qrcode.viewfinder") { scanning = true }
                        .buttonStyle(CantripButton(primary: true))
                    Text("End-to-end encrypted. You choose what to share after pairing.")
                        .font(.detail).foregroundStyle(Color.muted).multilineTextAlignment(.center)
                }.foregroundStyle(Color.ink).padding(.vertical, 8)
            #endif
        }.padding(.vertical, 8).disabled(account.busy != nil)
    }

    @ViewBuilder private func pairing(_ scan: Scan) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            if let waiting = account.waiting {
                Text("Check both screens").font(.headline)
                Text(scan.fingerprint(waiting)).font(.system(.largeTitle, design: .monospaced)).textSelection(
                    .disabled)
                #if os(macOS)
                    Text(
                        "Approve only if your iPhone shows this code. It will have access to any notes already in this account."
                    )
                    Button("Codes match. Pair iPhone") { account.approve(waiting) }
                        .buttonStyle(.borderedProminent).disabled(account.busy != nil)
                #else
                    Text("If the codes match, approve this iPhone on the Mac.")
                #endif
            } else {
                #if os(macOS)
                    Text("Open Connections on iPhone").font(.headline)
                    Text("Choose Cantrip account, then Scan Mac code. This code expires in five minutes.")
                    if let image = qr(scan.code) {
                        Image(decorative: image, scale: 1).interpolation(.none).resizable().scaledToFit()
                            .frame(width: 224, height: 224).padding(12).background(.white)
                            .frame(maxWidth: .infinity).privacySensitive()
                    }
                #endif
            }
            Button("Cancel pairing") { account.resetScan() }
        }.padding(.vertical, 8)
    }

    #if os(macOS)
        private func qr(_ text: String) -> CGImage? {
            let filter = CIFilter.qrCodeGenerator()
            filter.message = Data(text.utf8)
            filter.correctionLevel = "M"
            guard let image = filter.outputImage else { return nil }
            return CIContext().createCGImage(image, from: image.extent)
        }
    #endif

    @ViewBuilder private var status: some View {
        Label(account.paired ? "\(other) paired" : "Account ready", systemImage: "lock.shield").font(.headline)
        if account.scan == nil {
            #if os(macOS)
                if !account.paired {
                    Button("Pair iPhone", systemImage: "qrcode") { account.pair() }
                        .buttonStyle(.borderedProminent).disabled(account.busy != nil)
                }
            #endif
            VStack(alignment: .leading, spacing: 6) {
                ProgressView(value: Double(account.used), total: 1_000_000_000)
                HStack {
                    Text("\(account.used.formatted(.byteCount(style:.decimal))) of 1 GB")
                    Spacer()
                    if let date = account.lastSync { Text("Synced \(date,style:.time)") }
                }.font(.caption).foregroundStyle(.secondary)
            }
        }
    }

    private var credentials: some View {
        Section {
            ForEach(["Gemini", "OpenRouter"], id: \.self) { name in
                let active = account.keys.contains(name)
                HStack {
                    Text(name)
                    Spacer()
                    #if os(macOS)
                        if active {
                            Button("Update") { sharing = name }
                            Button("Stop sharing") { account.share(name, enabled: false) }
                        } else {
                            Button("Share key") { sharing = name }
                        }
                    #else
                        Text(active ? "Shared" : "Not shared").foregroundStyle(.secondary)
                    #endif
                }
            }
        } header: {
            Text("API keys")
        } footer: {
            #if os(macOS)
                Text(
                    "Share each saved key once. Choose Update after changing a key. Stopping sharing prevents future retrieval. Rotate a key with its provider to invalidate copies."
                )
            #else
                Text("A key saved on this iPhone takes priority. Choose a cloud model in a note to use it.")
            #endif
        }.disabled(account.busy != nil)
    }

    private var library: some View {
        Section {
            if let date = account.since {
                if date != .distantPast {
                    Text("Sharing notes made since \(date.formatted())")
                } else {
                    Text("Sharing all completed notes")
                }
                Button("Stop sending notes") { account.upload(since: nil) }
            } else {
                Button("Send new notes only") { account.upload(since: Date()) }
            }
            if account.since != .distantPast {
                Button("Include existing notes…") { sendAll = true }
            }
        } header: {
            Text("From this device")
        } footer: {
            Text(
                "Sends completed dictation audio and text. Meetings stay local. Stopping or deleting a note leaves shared copies in your account."
            )
        }.disabled(account.busy != nil)
    }

    private var incoming: some View {
        Section("From \(other)") {
            ForEach(account.notes) { note in
                Button {
                    selected = note
                } label: {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(note.title).lineLimit(2)
                        Text(note.date.formatted()).font(.caption).foregroundStyle(.secondary)
                    }
                }
            }
        }
    }
    private var removal: some View {
        Section {
            if account.paired {
                Button("Disconnect iPhone", role: .destructive) { remove = true }
            }
            #if os(macOS)
                if account.linked {
                    Button("Delete account", role: .destructive) { destroy = true }
                }
            #else
                Button("Forget on this phone", role: .destructive) { destroy = true }
            #endif
        }.disabled(account.busy != nil)
    }
}

struct SharedNoteView: View {
    @ObservedObject var account: Account
    let note: SharedNote
    @Environment(\.dismiss) private var dismiss
    @State private var selected: String?
    @State private var copied = false

    private var versions: [String] {
        var seen = Set<String>()
        return note.versions.filter { name in
            guard let words = note.texts[name], !words.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return false }
            return seen.insert(words).inserted
        }
    }

    var body: some View {
        let names = versions
        let choice = selected.flatMap { names.contains($0) ? $0 : nil } ?? names.first
        VStack(alignment: .leading, spacing: 16) {
            HStack {
                Text(note.date.formatted()).foregroundStyle(.secondary)
                Spacer()
                Button("Done") { dismiss() }
            }
            ScrollView {
                VStack(alignment: .leading, spacing: 18) {
                    Text(note.title)
                        #if os(iOS)
                        .font(.heading)
                        #else
                        .font(.system(.title2, design: .serif))
                        #endif
                        .fixedSize(horizontal: false, vertical: true)
                    if let url = account.downloads[note.id] {
                        ShareLink(item: url) { Label("Share WAV", systemImage: "square.and.arrow.up") }
                    } else {
                        Button("Download WAV · \(note.size.formatted(.byteCount(style: .decimal)))") {
                            account.download(note)
                        }.disabled(account.busy != nil)
                    }
                    if let status = account.busy, !status.isEmpty { ProgressView(status) }
                    if let issue = account.problem { Text(issue).foregroundStyle(.orange) }
                    if let choice, let words = note.texts[choice] {
                        Divider()
                        if names.count > 1 {
                            Picker("Version", selection: Binding(get: { choice }, set: { selected = $0; copied = false })) {
                                ForEach(names, id: \.self) { name in Text(note.label(name)).tag(name) }
                            }
                            .pickerStyle(.menu)
                        } else { Text(note.label(choice)).font(.headline) }
                        ViewThatFits(in: .horizontal) {
                            HStack { actions(words) }
                            VStack(alignment: .leading) { actions(words) }
                        }
                        Text(words).textSelection(.enabled).frame(maxWidth: .infinity, alignment: .leading)
                            .accessibilityIdentifier("shared-transcript")
                    } else {
                        Text("Audio only").foregroundStyle(.secondary)
                    }
                }.frame(maxWidth: .infinity, alignment: .leading)
            }
        }.padding(24)
            .onChange(of: note) { _, _ in copied = false }
            #if os(macOS)
                .frame(width: 500, height: 540)
            #else
                .font(.copy).foregroundStyle(Color.ink).background(Color.canvas)
            #endif
    }

    @ViewBuilder private func actions(_ words: String) -> some View {
        Button {
            #if os(iOS)
                UIPasteboard.general.setItems([["public.utf8-plain-text": words]], options: [.localOnly: true])
                copied = true
                AccessibilityNotification.Announcement("Copied").post()
            #else
                NSPasteboard.general.clearContents()
                copied = NSPasteboard.general.setString(words, forType: .string)
            #endif
        } label: {
            Label(copied ? "Copied" : "Copy", systemImage: "doc.on.doc")
        }
        .accessibilityIdentifier("copy-shared")
        #if os(iOS)
        .buttonStyle(CantripButton(primary: true))
        #endif
        ShareLink(item: words) { Label("Share", systemImage: "square.and.arrow.up") }
            #if os(iOS)
            .buttonStyle(CantripButton())
            #endif
    }
}
