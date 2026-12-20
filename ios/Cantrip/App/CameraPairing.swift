import AVFoundation
import SwiftUI

struct CameraPairing: View {
    let accept: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var scene
    @Environment(\.openURL) private var openURL

    private enum Phase { case permission, opening, scanning, denied, unavailable, finished }
    @State private var phase = Phase.permission
    @State private var wrongCode = false
    @State private var attempt = 0

    var body: some View {
        NavigationStack {
            VStack(spacing: 0) {
                ZStack {
                    Color.canvas
                    if scene == .active && (phase == .opening || phase == .scanning) {
                        QRPreview { event in
                            guard scene == .active, phase == .opening || phase == .scanning else { return }
                            switch event {
                            case .ready: phase = .scanning
                            case .unavailable: phase = .unavailable
                            case .unrelated: wrongCode = true
                            case .code(let value):
                                phase = .finished
                                accept(value)
                            }
                        }
                    }
                    switch phase {
                    case .permission, .opening:
                        ProgressView("Opening camera…")
                            .frame(maxWidth: .infinity, maxHeight: .infinity).background(Color.canvas)
                    case .denied, .unavailable:
                        recovery
                    case .scanning, .finished:
                        EmptyView()
                    }
                }
                if phase == .opening || phase == .scanning {
                    Text(wrongCode ? "That’s a different QR code. Use the one in Cantrip on your other device."
                                   : "Center the whole code in view. Cantrip scans automatically.")
                        .font(.copy).multilineTextAlignment(.center)
                        .padding().frame(maxWidth: .infinity).background(Color.canvas)
                }
            }
            .foregroundStyle(Color.ink)
            .navigationTitle("Pair a device").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel") { phase = .finished; dismiss() }
                }
            }
            .task(id: attempt) { await open() }
            .onChange(of: scene) { _, new in
                guard phase != .finished else { return }
                phase = .permission
                if new == .active { attempt += 1 }
            }
            .task(id: phase) {
                guard phase == .opening else { return }
                do { try await Task.sleep(for: .seconds(6)) } catch { return }
                if phase == .opening { phase = .unavailable }
            }
        }
        .tint(.cantrip)
    }

    private func open() async {
        guard scene == .active else { return }
        wrongCode = false
        phase = .permission
        guard AVCaptureDevice.default(.builtInWideAngleCamera, for: .video, position: .back) != nil else {
            phase = .unavailable
            return
        }
        let allowed = await AVCaptureDevice.requestAccess(for: .video)
        guard !Task.isCancelled, scene == .active, phase == .permission else { return }
        phase = allowed ? .opening : .denied
    }

    private var recovery: some View {
        ContentUnavailableView {
            Label(phase == .denied ? "Camera access is off" : "Camera unavailable", systemImage: "camera")
        } description: {
            Text(phase == .denied ? "Allow camera access for Cantrip in Settings, then return here."
                 : "Close other camera apps and try again on your iPhone.")
        } actions: {
            if phase == .denied, let url = URL(string: UIApplication.openSettingsURLString) {
                Button("Open Settings") { openURL(url) }
            } else {
                Button("Try again") { attempt += 1 }
            }
        }
    }
}
