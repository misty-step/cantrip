import Combine
import AVFAudio
import SwiftUI
import UIKit

@main struct CantripApp: App {
    var body: some Scene { WindowGroup { NotesView().tint(.cantrip) } }
}

private struct NotesView: View {
    @StateObject private var recorder = Recorder()
    @State private var unsaved: [URL: String] = [:]

    var body: some View {
        NavigationStack {
            List {
                CapturePanel(
                    seconds: recorder.recording ? recorder.seconds : nil,
                    level: recorder.level, source: recorder.recording ? recorder.source : "",
                    noSound: recorder.noSound, asking: recorder.asking, message: recorder.message
                ) {
                    if recorder.recording { recorder.stop() }
                    else { Task { await recorder.start() } }
                }
                .listRowBackground(Color.clear)
                .listRowInsets(EdgeInsets())
                if !recorder.notes.isEmpty {
                    Section("Voice notes") {
                        ForEach(recorder.notes) { note in
                            Button { recorder.open = note } label: {
                                HStack {
                                    VStack(alignment: .leading) {
                                        Text(note.created.formatted(date: .abbreviated, time: .standard))
                                            .foregroundStyle(.primary)
                                        if !note.complete { Text("Interrupted").font(.caption) }
                                        if unsaved[note.id] != nil { Text("Unsaved transcript").font(.caption) }
                                    }
                                    Spacer()
                                    Image(systemName: "chevron.right")
                                }.frame(minHeight: 44)
                            }
                        }.disabled(recorder.recording || recorder.asking)
                    }
                }
            }
            .navigationTitle("Cantrip").navigationBarTitleDisplayMode(.inline)
            .navigationDestination(item: $recorder.open) { note in
                NoteView(note: note, unsaved: $unsaved[note.id])
            }
        }
        .onAppear { recorder.reload() }
        .task(id: recorder.recording) {
            while recorder.recording && !Task.isCancelled {
                recorder.poll()
                try? await Task.sleep(for: .milliseconds(125))
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: AVAudioSession.interruptionNotification)) { event in
            if (event.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt)
                == AVAudioSession.InterruptionType.began.rawValue {
                recorder.stop(interrupted: true)
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: UIApplication.didEnterBackgroundNotification)) { _ in
            recorder.checkpoint()
        }
        .onChange(of: recorder.noSound) { _, silent in
            if silent { AccessibilityNotification.Announcement("No sound detected. Check the microphone.").post() }
        }
    }
}
