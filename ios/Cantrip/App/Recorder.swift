import AVFAudio
import Combine
import Foundation

@MainActor final class Recorder: NSObject, ObservableObject, AVAudioRecorderDelegate {
    @Published private(set) var notes: [Take] = []
    @Published private(set) var asking = false
    @Published private(set) var recording = false
    @Published private(set) var seconds = 0.0
    @Published private(set) var noSound = false
    @Published private(set) var level = 0.0
    @Published private(set) var message: String?
    @Published var open: Take?

    private var input: AVAudioRecorder?
    private var take: Take?
    private var started = 0.0
    private var lastSync = 0.0
    private var syncing: Task<Void, Never>?
    private var watch = InputWatch()
    private let session = AVAudioSession.sharedInstance()

    var source: String { session.currentRoute.inputs.first?.portName ?? "Microphone" }

    private func root() throws -> URL {
        var directory = URL.applicationSupportDirectory.appending(path: "Takes", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try directory.setResourceValues(values)
        return directory
    }

    func reload() {
        do { notes = try Take.list(in: root()) }
        catch { message = "Can’t open the archive. Check storage and try again." }
    }

    func start() async {
        guard !recording, !asking else { return }
        asking = true
        message = nil
        defer { asking = false }
        guard await AVAudioApplication.requestRecordPermission() else {
            message = "Allow microphone access for Cantrip in Settings."
            return
        }
        do {
            try session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker])
            try session.setActive(true)
            let note = try Take.start(in: root())
            let mic = try AVAudioRecorder(url: note.audio, settings: [
                AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 16_000,
                AVNumberOfChannelsKey: 1, AVLinearPCMBitDepthKey: 16,
                AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false,
            ])
            mic.delegate = self
            mic.isMeteringEnabled = true
            guard mic.prepareToRecord() else { throw NoteError.empty }
            try FileManager.default.setAttributes(
                [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication],
                ofItemAtPath: note.audio.path
            )
            guard mic.record() else { throw NoteError.empty }
            watch = InputWatch()
            noSound = false
            started = ProcessInfo.processInfo.systemUptime
            lastSync = started
            seconds = 0
            level = 0
            input = mic
            take = note
            recording = true
        } catch {
            try? session.setActive(false, options: .notifyOthersOnDeactivation)
            message = "Recording didn’t start. Check the microphone and available storage."
        }
    }

    func poll() {
        guard let input else { return }
        guard input.isRecording else { stop(interrupted: true); return }
        input.updateMeters()
        seconds = input.currentTime
        let peak = input.peakPower(forChannel: 0)
        noSound = watch.observe(elapsed: ProcessInfo.processInfo.systemUptime - started,
                                recorded: seconds, peakDB: peak)
        level = noSound ? 0 : max(0, min(1, (Double(peak) + 60) / 60))
        if ProcessInfo.processInfo.systemUptime - lastSync >= 5 { checkpoint() }
    }

    /// Keep storage waits out of the meter and stop button paths. A late
    /// failure on an earlier note must never stop a new recording.
    func checkpoint() {
        guard let note = take, syncing == nil else { return }
        lastSync = ProcessInfo.processInfo.systemUptime
        syncing = Task { [weak self] in
            let result = await Task.detached(priority: .utility) { try note.checkpoint() }.result
            guard let self, take == note else { return }
            syncing = nil
            if case .failure = result { storageFailure() }
        }
    }

    private func storageFailure() {
        stop(interrupted: true)
        message = "Recording stopped. Check free storage and review the saved audio."
    }

    nonisolated func audioRecorderEncodeErrorDidOccur(_ recorder: AVAudioRecorder, error: Error?) {
        let url = recorder.url
        Task { @MainActor [weak self] in
            guard self?.input?.url == url else { return }
            self?.storageFailure()
        }
    }

    func stop(interrupted: Bool = false) {
        guard let input, let note = take else { return }
        self.input = nil
        take = nil
        syncing = nil
        let cleanStop = input.isRecording && !interrupted
        let recorded = cleanStop ? max(seconds, input.currentTime) : seconds
        input.stop()
        recording = false
        try? session.setActive(false, options: .notifyOthersOnDeactivation)
        if cleanStop {
            do { try note.finish(recorded: recorded); open = note }
            catch { message = "Couldn’t confirm a complete recording. Check the saved audio." }
        } else {
            try? note.checkpoint()
            message = "Recording interrupted. Review the audio before starting a new note."
        }
        reload()
    }
}
