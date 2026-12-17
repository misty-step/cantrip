#if DEBUG && targetEnvironment(simulator)
import AVFAudio
import Foundation
import SwiftUI

/// Only for the UI test on a new simulator. Never replace existing notes.
enum SampleNotes {
    static func install() {
        let root = URL.applicationSupportDirectory.appending(path: "Takes", directoryHint: .isDirectory)
        do {
            try FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
            guard try Take.list(in: root).isEmpty else { return }
            let take = try Take.start(in: root)
            try silence(take.audio)
            try take.finish(recorded: 1)
            try take.rename("Weekend walk")
            try take.save("So, um, let's meet at the lighthouse on Sunday.")
            guard let raw = try take.versions().first else { return }
            try take.saveEdit("Let’s meet at the lighthouse on Sunday.", for: raw, mode: .clean)
            try take.saveEdit("Meet me at the lighthouse this Sunday.", for: raw, mode: .elevate)
        } catch { assertionFailure("Could not seed the simulator archive") }
    }

    private static func silence(_ to: URL) throws {
        let format = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: 16_000,
                                   channels: 1, interleaved: true)!
        let writer = try AVAudioFile(forWriting: to, settings: format.settings,
                                     commonFormat: .pcmFormatInt16, interleaved: true)
        let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 16_000)!
        buffer.frameLength = 16_000
        memset(buffer.int16ChannelData![0], 0, 32_000)
        try writer.write(from: buffer)
    }
}
/// Deterministic input for a fresh simulator. Never activates an audio
/// session. Uses the real meter and signal, including quiet transitions.
struct SampleMeter: View {
    @StateObject private var meter = InputMeter()
    @State private var second = 0
    @State private var silent = false
    @State private var running = true

    var body: some View {
        CapturePanel(seconds: running ? Double(second) : nil, level: 0,
                     source: "Simulated microphone", noSound: silent, asking: false,
                     message: nil, meter: meter) { running.toggle() }
            .padding(.horizontal, 20)
            .frame(maxHeight: .infinity)
            .background(Color.canvas.ignoresSafeArea())
            .task(id: running) {
                guard running else { return }
                let start = ProcessInfo.processInfo.systemUptime
                var watch = InputWatch()
                while !Task.isCancelled {
                    let time = ProcessInfo.processInfo.systemUptime - start
                    let stage = Int(time) % 10
                    let speech = Float(sin(time * 13) * 5 + sin(time * 6) * 4)
                    let power: Float = stage < 3 ? -42 + speech : stage < 7 ? -19 + speech : -100
                    let quiet = watch.observe(elapsed: time, recorded: time, peakDB: power + 7)
                    if quiet != silent { silent = quiet }
                    if Int(time) != second { second = Int(time) }
                    meter.level = InputWatch.level(average: power, peak: power + 7)
                    try? await Task.sleep(for: .milliseconds(33))
                }
            }
    }
}
#endif
