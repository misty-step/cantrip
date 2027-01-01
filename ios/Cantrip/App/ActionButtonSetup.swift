import ActivityKit
import AppIntents
import AVFAudio
import SwiftUI

struct ActionButtonSetup: View {
    @Environment(\.scenePhase) private var phase
    @State private var permission = AVAudioApplication.shared.recordPermission
    @State private var activities = ActivityAuthorizationInfo().areActivitiesEnabled

    var body: some View {
        List {
            Section {
                Label("Press and hold to record.", systemImage: "mic.fill")
                Label("Hold again to save.", systemImage: "stop.fill")
            } header: {
                Text("Toggle recording").font(.heading)
            } footer: {
                Text("In Settings → Action Button, swipe to Shortcut. Tap Choose a Shortcut → Cantrip → Toggle recording.")
                    .accessibilityIdentifier("action-button-instructions")
            }
            .listRowBackground(Color.surface)
            Section {
                LabeledContent("Microphone", value: permission == .granted ? "Allowed" : "Required")
                LabeledContent("Live Activities", value: activities ? "On" : "Off")
                if permission == .denied || !activities {
                    Link("Open Cantrip settings", destination: URL(string: UIApplication.openSettingsURLString)!)
                }
            } footer: {
                if permission == .undetermined {
                    Text("Tap Record in Cantrip once to allow microphone access.")
                }
                if !activities {
                    Text("Turn on Live Activities to record from the Lock Screen.")
                }
            }
            .listRowBackground(Color.surface)
            ShortcutsLink()
                .frame(maxWidth: .infinity)
                .listRowBackground(Color.clear)
        }
        .font(.copy).foregroundStyle(Color.ink)
        .headerProminence(.increased).textCase(nil)
        .scrollContentBackground(.hidden).background(Color.canvas)
        .navigationTitle("Action button").navigationBarTitleDisplayMode(.inline)
        .onChange(of: phase) { _, phase in
            guard phase == .active else { return }
            permission = AVAudioApplication.shared.recordPermission
            activities = ActivityAuthorizationInfo().areActivitiesEnabled
        }
    }
}
