import Combine
import AVFAudio
import SwiftUI
import UIKit

@main struct CantripApp: App {
    init() { Manaburn.register() }

    var body: some Scene {
        WindowGroup {
            NotesView()
                .font(.copy)
                .tint(.cantrip)
        }
    }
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
                    Section {
                        ForEach(recorder.notes) { note in
                            Button { recorder.open = note } label: {
                                HStack(spacing: 12) {
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(note.created.formatted(date: .abbreviated, time: .omitted))
                                            .font(.control)
                                        Text(note.created.formatted(date: .omitted, time: .standard))
                                            .font(.metadata).foregroundStyle(Color.muted)
                                        if !note.complete {
                                            Label("Interrupted", systemImage: "exclamationmark.triangle")
                                                .font(.detail).foregroundStyle(Color.cantrip)
                                        }
                                        if unsaved[note.id] != nil {
                                            Text("Unsaved transcript").font(.detail).foregroundStyle(Color.cantrip)
                                        }
                                    }
                                    Spacer()
                                    Image(systemName: "chevron.right")
                                        .font(.detail).foregroundStyle(Color.muted)
                                }
                                .frame(minHeight: 48)
                                .foregroundStyle(Color.ink)
                                .contentShape(Rectangle())
                            }
                            .listRowBackground(Color.surface)
                        }.disabled(recorder.recording || recorder.asking)
                    } header: {
                        Text("Voice notes").font(.heading).textCase(nil).foregroundStyle(Color.ink)
                    }
                }
            }
            .scrollContentBackground(.hidden)
            .background(Color.canvas)
            .navigationTitle("Cantrip").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) {
                    HStack(spacing: 6) {
                        Image("cantrip-currents").renderingMode(.template)
                            .resizable().scaledToFit().frame(width: 23, height: 23)
                            .foregroundStyle(Color(uiColor: Manaburn.accent))
                            .accessibilityHidden(true)
                        Text("Cantrip").font(.custom(Manaburn.display, size: 27, relativeTo: .headline))
                            .dynamicTypeSize(...DynamicTypeSize.xLarge)
                            .foregroundStyle(Color.ink)
                    }
                    .accessibilityAddTraits(.isHeader)
                }
            }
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
