import SwiftUI

struct AccountView: View {
    let account: Account
    @State private var joinCode = ""
    @State private var invite = ""
    @State private var scanning = false
    @State private var selected: SharedNote?
    @State private var confirmation: Confirmation?

    private struct Confirmation {
        let title, message, action, op, arg: String
        var destructive = false
    }

    var body: some View {
        Form {
            Section {
                if account.pairing {
                    pairing
                } else if let key = account.newKey {
                    signInKey(key)
                } else if account.enrolled {
                    status
                } else if !account.device.isEmpty {
                    Button("Reconnect to your account") { account.start() }
                } else {
                    intro
                }
                if let message = account.busy, !message.isEmpty {
                    HStack { ProgressView().controlSize(.small); Text(message) }
                }
                if let issue = account.problem {
                    Label(issue, systemImage: "exclamationmark.triangle")
                        .foregroundStyle(.orange).accessibilityLabel(issue)
                }
            }
            #if os(iOS)
            .listRowBackground(Color.surface)
            #endif
            if (account.enrolled || !account.device.isEmpty) && !account.pairing && account.newKey == nil {
                if account.enrolled {
                    devices
                    credentials
                    library
                    if !account.notes.isEmpty { incoming }
                }
                removal
            }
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
            confirmation?.title ?? "",
            isPresented: Binding(get: { confirmation != nil }, set: { if !$0 { confirmation = nil } }),
            titleVisibility: .visible, presenting: confirmation
        ) { choice in
            Button(choice.action, role: choice.destructive ? .destructive : nil) {
                account.perform(choice.op, choice.arg, message: "Updating account…")
            }
        } message: { choice in
            Text(choice.message)
        }
        .onAppear { account.start() }
    }

    private var intro: some View {
        VStack(alignment: .leading, spacing: 12) {
            #if os(iOS)
                AmbientSignal().frame(height: 60).accessibilityHidden(true)
                Text("Connect your devices").font(.heading)
            #else
                ParticleSignal(time: nil, level: 0, silent: false).frame(height: 60).accessibilityHidden(true)
                Text("Connect your devices").font(.system(.largeTitle, design: .serif))
            #endif
            Text("Use your sign-in key, or a code from Add device on a device you already use.")
                .fixedSize(horizontal: false, vertical: true)
            #if os(iOS)
                Button("Scan key or code", systemImage: "qrcode.viewfinder") { scanning = true }
                    .buttonStyle(CantripButton(primary: true))
            #endif
            HStack {
                SecureField("Paste sign-in key or code", text: $joinCode)
                    .autocorrectionDisabled()
                Button("Join") {
                    account.join(joinCode)
                    joinCode = ""
                }
                #if os(macOS)
                .buttonStyle(.borderedProminent)
                #else
                .buttonStyle(.bordered)
                #endif
                .disabled(joinCode.isEmpty)
            }
            Divider()
            Text("New to Cantrip accounts?").font(.headline)
            Text("Your words and preferences sync when you connect. Notes and API keys stay local until you share them. Every connected device can manage the account.")
                .font(.callout).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
            SecureField("Private beta invitation", text: $invite).autocorrectionDisabled()
            Button("Create Cantrip account") {
                account.perform("create", invite.trimmingCharacters(in: .whitespacesAndNewlines), message: "Creating account…")
                invite = ""
            }.buttonStyle(.bordered)
        }.padding(.vertical, 8).disabled(account.busy != nil)
    }

    private var pairing: some View {
        VStack(alignment: .leading, spacing: 12) {
            if let fingerprint = account.fingerprint {
                Text("Check both screens").font(.headline)
                Text(fingerprint).font(.system(.largeTitle, design: .monospaced))
                    .textSelection(.disabled).privacySensitive()
                if account.joining {
                    Text("Approve on the other device only if both codes match.")
                } else {
                    Text("Approve only if both codes match. This device will be able to read shared notes, use shared keys and remove any device.")
                        .fixedSize(horizontal: false, vertical: true)
                    Button("Codes match. Approve device") {
                        account.perform("approve", fingerprint, message: "Approving device…")
                    }.buttonStyle(.borderedProminent)
                }
            } else if let code = account.code, !account.joining {
                Text("On the new device").font(.headline)
                Text("Open Cantrip account and scan or paste this code within five minutes.")
                    .fixedSize(horizontal: false, vertical: true)
                if let image = Scan(code: code).qrImage() {
                    Image(decorative: image, scale: 1).interpolation(.none).resizable().scaledToFit()
                        .frame(width: 224, height: 224).padding(20).background(.white)
                        .frame(maxWidth: .infinity).privacySensitive()
                }
                Button("Copy pairing code", systemImage: "doc.on.doc") { copy(code) }.buttonStyle(.bordered)
            } else {
                Text("Waiting for the other device…")
            }
            Button("Cancel pairing") { account.perform("cancel", message: "Canceling…") }.buttonStyle(.bordered)
        }.padding(.vertical, 8).disabled(account.busy != nil)
    }

    private func signInKey(_ key: String) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("Your sign-in key").font(.headline)
            Text("Save this key in your password manager. Anyone who has it can join your account.")
                .fixedSize(horizontal: false, vertical: true)
            if let image = Scan(code: key).qrImage() {
                Image(decorative: image, scale: 1).interpolation(.none).resizable().scaledToFit()
                    .frame(width: 224, height: 224).padding(20).background(.white)
                    .frame(maxWidth: .infinity).privacySensitive()
            }
            HStack {
                Button("Copy sign-in key", systemImage: "doc.on.doc") { copy(key) }.buttonStyle(.borderedProminent)
                Button("Done") { account.newKey = nil }.buttonStyle(.bordered)
            }
        }.padding(.vertical, 8)
    }

    /// Codes stay off the shared clipboard and leave it after five minutes.
    private func copy(_ code: String) {
        #if os(iOS)
            UIPasteboard.general.setItems([["public.utf8-plain-text": code]],
                options: [.localOnly: true, .expirationDate: Date().addingTimeInterval(300)])
        #else
            NSPasteboard.general.clearContents()
            NSPasteboard.general.setString(code, forType: .string)
        #endif
    }

    @ViewBuilder private var status: some View {
        Label("End-to-end encrypted", systemImage: "lock.shield").font(.headline)
        VStack(alignment: .leading, spacing: 6) {
            ProgressView(value: Double(account.used), total: Double(account.limit))
            HStack {
                Text("\(account.used.formatted(.byteCount(style: .decimal))) of \(account.limit.formatted(.byteCount(style: .decimal)))")
                Spacer()
                if let date = account.lastSync { Text("Synced \(date, style: .time)") }
            }.font(.caption).foregroundStyle(.secondary)
        }
        HStack {
            Button("Add device", systemImage: "qrcode") {
                account.perform("pair", message: "Preparing code…")
            }.buttonStyle(.borderedProminent)
            Button("Sync now", systemImage: "arrow.triangle.2.circlepath") {
                account.perform("sync", message: "Syncing…")
            }.buttonStyle(.bordered)
        }.disabled(account.busy != nil)
    }

    private var devices: some View {
        Section {
            ForEach(account.devices, id: \.self) { id in
                let label = id == account.signin ? "Sign-in key" : account.labels[id] ?? String(id.prefix(12))
                HStack {
                    Text(label).monospaced()
                    Spacer()
                    if id == account.device {
                        Text("This device").foregroundStyle(.secondary)
                    } else {
                        Button("Remove", role: .destructive) {
                            confirmation = Confirmation(
                                title: "Remove device \(label)?",
                                message: "Stops future access. Downloaded copies remain. Rotate exposed API keys with your providers.",
                                action: "Remove device", op: "revoke", arg: id, destructive: true)
                        }.accessibilityLabel("Remove device \(label)")
                    }
                }
            }
            if account.signin == nil {
                Button("Create sign-in key") { account.perform("key", message: "Creating key…") }
            }
        } header: {
            Text("Devices")
        } footer: {
            Text("Every device can manage this account. Match the name shown on each device before removing one.")
        }.disabled(account.busy != nil)
    }

    private var credentials: some View {
        Section {
            ForEach(["Gemini", "OpenRouter"], id: \.self) { name in
                let active = account.keys.contains(name)
                VStack(alignment: .leading, spacing: 6) {
                    Text(active ? "\(name) · Shared" : name)
                    HStack {
                        Button(active ? "Update" : "Share key") {
                            confirmation = Confirmation(
                                title: "Share your \(name) key?",
                                message: "Every connected device can use the key saved here and spend its provider balance.",
                                action: "Share key", op: "share", arg: name)
                        }.buttonStyle(.bordered)
                        if active {
                            Button("Stop sharing", role: .destructive) {
                                confirmation = Confirmation(
                                    title: "Stop sharing \(name)?",
                                    message: "This stops new downloads. Rotate the key with your provider to invalidate copies.",
                                    action: "Stop sharing", op: "unshare", arg: name, destructive: true)
                            }.buttonStyle(.bordered)
                        }
                    }
                }
            }
        } header: {
            Text("API keys")
        } footer: {
            Text("Keys saved on this device take priority. Sharing doesn’t turn on cloud processing.")
        }.disabled(account.busy != nil)
    }

    private var library: some View {
        Section {
            if account.send != "off" {
                Text(account.send == "all" ? "Sharing all completed notes" : "Sharing new notes")
                Button("Stop sending notes") { account.perform("send", "off", message: "Stopping…") }
            } else {
                Button("Send new notes only") { account.perform("send", "new", message: "Updating sharing…") }
            }
            if account.send != "all" {
                Button("Include existing notes…") {
                    confirmation = Confirmation(
                        title: "Send existing and future notes?",
                        message: "This includes original audio and text. Deleting a note on this iPhone also deletes its account copy.",
                        action: "Include all completed notes", op: "send", arg: "all")
                }
            }
        } header: {
            Text("From this device")
        } footer: {
            VStack(alignment: .leading, spacing: 8) {
                Text("Sends the audio and text of completed dictations, and of meetings recorded on a computer. Stopping leaves shared copies in your account.")
                #if os(iOS)
                    if account.send != "off" {
                        Text(Wakeups.keysStayLocked
                            ? "A note recorded while this iPhone is locked waits until you open Cantrip."
                            : UIApplication.shared.backgroundRefreshStatus == .available
                            ? "Notes also leave while Cantrip is closed or this iPhone is locked."
                            : "Background App Refresh is off for Cantrip. A note that can’t leave right away waits until you open Cantrip. Turn it on in Settings.")
                    }
                #endif
            }
        }.disabled(account.busy != nil)
    }

    private var incoming: some View {
        Section("From other devices") {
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
                Button("Remove this device", role: .destructive) {
                    confirmation = Confirmation(
                        title: "Remove this device?",
                        message: "Stops account access here. Your local recordings stay on this device.",
                        action: "Remove device", op: "revoke", arg: account.device, destructive: true)
                }
            }
            Button("Forget account here", role: .destructive) {
                confirmation = Confirmation(
                    title: "Forget this account?",
                    message: "Forgets local access only. You’ll need another connected device or your sign-in key to rejoin. Without either, you’ll lose access permanently.",
                    action: "Forget account", op: "leave", arg: "", destructive: true)
            }
            if account.enrolled {
                Button("Delete account", role: .destructive) {
                    confirmation = Confirmation(
                        title: "Delete the account for everyone?",
                        message: "All shared notes, words and keys will be deleted from the service. Local recordings and downloads remain. This can’t be undone.",
                        action: "Delete account", op: "destroy", arg: "", destructive: true)
                }
            }
        }.disabled(account.busy != nil)
    }
}

struct SharedNoteView: View {
    let account: Account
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
