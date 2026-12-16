import AVFAudio
import Combine
import Foundation
import UIKit

@MainActor final class Recorder: NSObject, ObservableObject, AVAudioRecorderDelegate, AVAudioPlayerDelegate {
    static let shared = Recorder()

    @Published private(set) var playback: AVAudioPlayer?
    @Published private(set) var notes: [Take] = []
    @Published private(set) var asking = false
    @Published private(set) var recording = false
    @Published private(set) var seconds = 0.0
    @Published private(set) var noSound = false
    @Published private(set) var level = 0.0
    @Published private(set) var message: String?
    @Published var open: Take?

    private let activity = RecordingActivity()
    private var monitoring: Task<Void, Never>?
    private var subscriptions = Set<AnyCancellable>()
    private var input: AVAudioRecorder?
    private var take: Take?
    private var started = 0.0
    private var lastSync = 0.0
    private var syncing: Task<Void, Never>?
    private var watch = InputWatch()
    private let session = AVAudioSession.sharedInstance()

    var activeID: URL? { take?.id }
    var source: String { session.currentRoute.inputs.first?.portName ?? "Microphone" }

    private override init() {
        super.init()
        let center = NotificationCenter.default
        center.publisher(for: AVAudioSession.interruptionNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] event in
                if (event.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt)
                    == AVAudioSession.InterruptionType.began.rawValue {
                    self?.interrupt()
                }
            }.store(in: &subscriptions)
        center.publisher(for: AVAudioSession.mediaServicesWereLostNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.interrupt() }
            .store(in: &subscriptions)
        center.publisher(for: UIApplication.didEnterBackgroundNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.checkpoint() }
            .store(in: &subscriptions)
    }

    private func interrupt() {
        stopPlayback()
        stop(interrupted: true)
    }

    // A shortcut can arrive while a previous take is playing. Keep ownership
    // of the audio session here so a departing detail screen can't shut it off.
    func play(_ source: URL) throws {
        guard !recording, !asking else { throw NoteError.unavailable }
        stopPlayback()
        do {
            try session.setCategory(.playback)
            try session.setActive(true)
            let player = try AVAudioPlayer(contentsOf: source)
            player.delegate = self
            guard player.play() else { throw NoteError.empty }
            playback = player
        } catch {
            try? session.setActive(false, options: .notifyOthersOnDeactivation)
            throw error
        }
    }

    func stopPlayback() {
        guard let player = playback else { return }
        playback = nil
        player.stop()
        try? session.setActive(false, options: .notifyOthersOnDeactivation)
    }

    nonisolated func audioPlayerDidFinishPlaying(_ player: AVAudioPlayer, successfully flag: Bool) {
        playbackEnded(ObjectIdentifier(player))
    }

    nonisolated func audioPlayerDecodeErrorDidOccur(_ player: AVAudioPlayer, error: Error?) {
        playbackEnded(ObjectIdentifier(player))
    }

    private nonisolated func playbackEnded(_ id: ObjectIdentifier) {
        Task { @MainActor [weak self] in
            guard let player = self?.playback, ObjectIdentifier(player) == id else { return }
            self?.stopPlayback()
        }
    }

    private func root() throws -> URL {
        var directory = URL.applicationSupportDirectory.appending(path: "Takes", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try directory.setResourceValues(values)
        return directory
    }

    func reload() {
        do { notes = try Take.list(in: root()).filter { $0.id != activeID } }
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
        begin(fromShortcut: false)
    }

    func toggleFromShortcut() throws {
        guard !asking else { throw ShortcutError("Finish granting microphone access in Cantrip.") }
        if recording {
            stop()
        } else {
            switch AVAudioApplication.shared.recordPermission {
            case .granted: begin(fromShortcut: true)
            case .denied: throw ShortcutError("Allow microphone access for Cantrip in Settings.")
            default: throw ShortcutError("Open Cantrip and tap Record to allow microphone access first.")
            }
        }
        if let message { throw ShortcutError(message) }
    }

    func stopActivity(token: String) {
        guard token == activity.token else { return }
        stop()
    }

    private func begin(fromShortcut: Bool) {
        message = nil
        guard activity.start(required: fromShortcut) else {
            message = "Enable Live Activities for Cantrip, or open Cantrip and tap Record."
            return
        }
        stopPlayback()
        do {
            try session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetoothHFP])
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
            open = nil
            recording = true
            monitoring = Task { [weak self] in
                while !Task.isCancelled, self?.take == note {
                    self?.poll()
                    try? await Task.sleep(for: .milliseconds(125))
                }
            }
        } catch {
            activity.end()
            try? session.setActive(false, options: .notifyOthersOnDeactivation)
            message = "Recording didn’t start. Check the microphone and available storage."
        }
    }

    private func poll() {
        guard let input else { return }
        guard input.isRecording else { stop(interrupted: true); return }
        input.updateMeters()
        seconds = input.currentTime
        let peak = input.peakPower(forChannel: 0)
        noSound = watch.observe(elapsed: ProcessInfo.processInfo.systemUptime - started,
                                recorded: seconds, peakDB: peak)
        level = noSound ? 0 : max(0, min(1, (Double(peak) + 60) / 60))
        guard activity.update(recorded: seconds, noSound: noSound) else {
            stop(interrupted: true)
            message = "The Live Activity ended. Review the saved audio before recording again."
            return
        }
        if ProcessInfo.processInfo.systemUptime - lastSync >= 5 { checkpoint() }
    }

    /// Keep storage waits out of the meter and stop button paths. A late
    /// failure on an earlier note must never stop a new recording.
    private func checkpoint() {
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
        message = nil
        monitoring?.cancel()
        monitoring = nil
        take = nil
        syncing = nil
        let cleanStop = input.isRecording && !interrupted
        let recorded = cleanStop ? max(seconds, input.currentTime) : seconds
        input.stop()
        activity.end()
        recording = false
        try? session.setActive(false, options: .notifyOthersOnDeactivation)
        if cleanStop {
            do {
                try note.finish(recorded: recorded)
                TranscriptionQueue.shared.enqueue(note)
                open = note
            } catch {
                message = "Couldn’t confirm a complete recording. Check the saved audio."
            }
        } else {
            try? note.checkpoint()
            message = "Recording interrupted. Review the audio before starting a new note."
        }
        reload()
    }
}

private struct ShortcutError: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}
