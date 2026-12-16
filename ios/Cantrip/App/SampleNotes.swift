#if DEBUG && targetEnvironment(simulator)
import AVFAudio
import Foundation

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
#endif
