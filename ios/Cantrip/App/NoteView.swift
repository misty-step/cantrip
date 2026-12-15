import AVFAudio
import SwiftUI
import UIKit

struct NoteView: View {
    let note: Take
    @Binding var unsaved: String?
    @State private var source: URL?
    @State private var player: AVAudioPlayer?
    @State private var versions = [URL]()
    @State private var selected = 0
    @State private var savedWords = ""
    private var words: String { unsaved ?? savedWords }
    @State private var message: String?
    @State private var transcribing = false

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 16) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(note.created.formatted(date: .long, time: .omitted))
                        .font(.heading).accessibilityAddTraits(.isHeader)
                    Text(note.created.formatted(date: .omitted, time: .standard))
                        .font(.metadata).foregroundStyle(Color.muted)
                }
                if !note.complete {
                    Label("Interrupted. The recording may end early.", systemImage: "exclamationmark.triangle")
                        .foregroundStyle(Color.cantrip)
                }
                if let source {
                    Button {
                        if let player, player.isPlaying { stopPlayback(); return }
                        do {
                            let session = AVAudioSession.sharedInstance()
                            try session.setCategory(.playback)
                            try session.setActive(true)
                            let audio = try AVAudioPlayer(contentsOf: source)
                            guard audio.play() else { throw NoteError.empty }
                            player = audio
                        } catch {
                            try? AVAudioSession.sharedInstance().setActive(false)
                            message = "Can’t play this audio. The file is still available to share."
                        }
                    } label: {
                        Label(player == nil ? "Play recording" : "Stop playback",
                              systemImage: player == nil ? "play.fill" : "stop.fill")
                    }
                }
                ShareLink(item: source ?? note.audio, subject: Text("Cantrip recording")) {
                    Label("Share audio", systemImage: "square.and.arrow.up")
                }
                Divider()
                if let unsaved {
                    Label("Transcript not saved. Copy it before closing Cantrip, or free space and try again.",
                          systemImage: "exclamationmark.triangle")
                        .foregroundStyle(Color.cantrip)
                    Button("Retry save") { save(unsaved) }
                }
                if unsaved == nil && versions.count > 1 {
                    Picker("Transcript", selection: $selected) {
                        ForEach(versions.indices, id: \.self) { index in
                            Text("Version \(versions.count - index)").tag(index)
                        }
                    }.onChange(of: selected) { _, _ in readText() }
                }
                if !words.isEmpty {
                    Text(words)
                        .lineSpacing(4).textSelection(.enabled)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(16)
                        .background(Color.surface, in: RoundedRectangle(cornerRadius: 12))
                    Button {
                        UIPasteboard.general.setItems([["public.utf8-plain-text": words]], options: [.localOnly: true])
                        message = "Copied on this iPhone."
                    } label: { Label("Copy text", systemImage: "doc.on.doc") }
                    ShareLink(item: words) { Label("Share text", systemImage: "square.and.arrow.up") }
                    #if CANTRIP_KEYBOARD
                    Button {
                        do {
                            guard let group = Transfer.container else { throw NoteError.unavailable }
                            try Transfer.offer(words, in: group)
                            message = "Switch to the Cantrip keyboard and tap Insert within two minutes."
                        } catch {
                            message = "Can’t reach the keyboard. Copy the text instead."
                        }
                    } label: { Label("Send to keyboard", systemImage: "keyboard") }
                    #endif
                }
                if let message { Text(message).foregroundStyle(Color.cantrip) }
                if source != nil && unsaved == nil {
                    if transcribing {
                        ProgressView("Transcribing on this iPhone…")
                    } else {
                        Button(words.isEmpty ? "Transcribe" : "Transcribe again") {
                            transcribing = true
                        }
                        .buttonStyle(CantripButton(primary: words.isEmpty))
                        Text("Apple Speech may need to download a language model. Audio stays on this device.")
                            .font(.detail).foregroundStyle(Color.muted)
                    }
                }
            }
            .buttonStyle(CantripButton())
            .foregroundStyle(Color.ink)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(20)
        }
        .background(Color.canvas)
        .navigationTitle("Voice note").navigationBarTitleDisplayMode(.inline)
        .task {
            loadVersions()
            do { source = try await Task.detached { [note] in try note.playable() }.value }
            catch { message = NoteError.empty.errorDescription }
        }
        .task(id: transcribing) {
            guard transcribing, let source else { return }
            message = nil
            defer { transcribing = false }
            do {
                let result = try await LocalSpeech.recognize(source)
                save(result)
            } catch let error as NoteError {
                message = error.errorDescription
            } catch {
                message = "Transcription failed. Your original audio is still here. Check storage and language support, then retry."
            }
        }
        .task(id: player != nil) {
            guard let player else { return }
            while player.isPlaying && !Task.isCancelled {
                try? await Task.sleep(for: .milliseconds(200))
            }
            if self.player === player { stopPlayback() }
        }
        .onDisappear { stopPlayback() }
    }

    private func save(_ result: String) {
        message = nil
        do {
            try note.save(result)
            unsaved = nil
            loadVersions()
        } catch NoteError.noWords {
            message = NoteError.noWords.errorDescription
        } catch {
            unsaved = result
        }
    }

    private func stopPlayback() {
        guard let player else { return }
        player.stop()
        self.player = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }

    private func loadVersions() {
        do {
            versions = try note.versions()
            selected = 0
            readText()
        } catch { message = "Can’t list saved transcripts." }
    }

    private func readText() {
        savedWords = ""
        guard versions.indices.contains(selected) else { return }
        do { savedWords = try String(contentsOf: versions[selected], encoding: .utf8) }
        catch { message = "Can’t read this version. Try another one or export the recording." }
    }
}
