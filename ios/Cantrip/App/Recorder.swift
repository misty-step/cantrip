import AVFAudio
import Combine
import Foundation
import UIKit
import os

/// Serial ownership prevents a late playback dismissal from deactivating the
/// next recording. None of the synchronous AVAudioSession calls run on MainActor.
private actor AudioSession {
    private var owner: UUID?

    func activate(_ id: UUID, record: Bool) throws {
        let session = AVAudioSession.sharedInstance()
        if record {
            do {
                try session.setCategory(.playAndRecord, mode: .default, options: [.defaultToSpeaker, .allowBluetoothHFP])
                try session.setActive(true)
            } catch {
                try adapt(session, after: AVAudioSession.ErrorCode(rawValue: (error as NSError).code))
                try session.setActive(true)
            }
        } else {
            try session.setCategory(.playback)
            try session.setActive(true)
        }
        owner = id
    }

    /// From a locked phone, iOS can refuse a session that also plays, or one
    /// that silences another app. Then only record, or record beside it.
    private func adapt(_ session: AVAudioSession, after refusal: AVAudioSession.ErrorCode?) throws {
        switch refusal {
        case .cannotStartPlaying:
            try session.setCategory(.record, mode: .default, options: [.allowBluetoothHFP])
        case .cannotInterruptOthers:
            try session.setCategory(.playAndRecord, mode: .default,
                                    options: [.defaultToSpeaker, .allowBluetoothHFP, .mixWithOthers])
        default: break
        }
    }

    func route() -> (String, TimeInterval) {
        let session = AVAudioSession.sharedInstance()
        return (session.currentRoute.inputs.first?.portName ?? "Microphone", session.ioBufferDuration)
    }

    func release(_ id: UUID) {
        guard owner == id else { return }
        owner = nil
        try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
    }
}

@MainActor final class Recorder: NSObject, ObservableObject, AVAudioRecorderDelegate, AVAudioPlayerDelegate {
    static let shared = Recorder()

    @Published private(set) var playback: AVAudioPlayer?
    @Published private(set) var notes: [Take] = []
    @Published private(set) var asking = false
    @Published private(set) var recording = false
    @Published private(set) var seconds = 0.0
    @Published private(set) var noSound = false
    let meter = InputMeter()
    @Published private(set) var source = "Microphone"
    @Published private(set) var message: String?
    @Published var open: Take?

    private let activity = RecordingActivity()
    private let shortcuts = RecordingShortcuts()
    private var monitoring: Task<Void, Never>?
    private var subscriptions = Set<AnyCancellable>()
    private var input: AVAudioRecorder?
    private var take: Take?
    private let signposts = OSSignposter(subsystem: "io.mistystep.cantrip.mobile", category: "Capture")
    private var latency: OSSignpostIntervalState?
    private var preparing: URL?
    private var started = 0.0
    private var lastSync = 0.0
    private var syncing: Task<Void, Never>?
    private var watch = InputWatch()
    private let session = AudioSession()
    private var playbackID: UUID?
    private var captureID: UUID?
    private var buffer = 0.0
    private var lastAudioTime = 0.0
    private var lastActivity = 0.0
    private var receipt = RecordingEnd()
    private var pending: CheckedContinuation<Void, Never>?
    private var finishing: Task<Void, Never>?

    var activeID: URL? { take?.id }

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
        center.publisher(for: AVAudioSession.routeChangeNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in
                guard let self, let id = self.captureID, self.recording else { return }
                Task {
                    let route = await self.session.route()
                    guard self.captureID == id, self.recording else { return }
                    (self.source, self.buffer) = route
                }
            }.store(in: &subscriptions)
        center.publisher(for: UIApplication.didEnterBackgroundNotification)
            .receive(on: DispatchQueue.main)
            .sink { [weak self] _ in self?.checkpoint() }
            .store(in: &subscriptions)
    }

    private func interrupt() {
        stopPlayback()
        if input == nil { captureID = nil }
        stop(reason: .interrupted)
    }

    // A shortcut can arrive while a previous take is playing. Keep ownership
    // of the audio session here so a departing detail screen can't shut it off.
    func play(_ source: URL) async throws {
        guard !recording, !asking else { throw NoteError.unavailable }
        stopPlayback()
        let id = UUID()
        playbackID = id
        do {
            try await session.activate(id, record: false)
            guard playbackID == id, !recording, !asking else {
                await session.release(id)
                return
            }
            let player = try AVAudioPlayer(contentsOf: source)
            player.delegate = self
            guard player.play() else { throw NoteError.empty }
            playback = player
        } catch {
            if playbackID == id { playbackID = nil }
            await session.release(id)
            throw error
        }
    }

    func stopPlayback() {
        guard let id = playbackID else { return }
        playbackID = nil
        playback?.stop()
        playback = nil
        Task { await session.release(id) }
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

    private nonisolated static func root() throws -> URL {
        var directory = URL.applicationSupportDirectory.appending(path: "Takes", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try directory.setResourceValues(values)
        Automatic.keepHere(directory)
        return directory
    }

    func reload() {
        do { notes = try Take.list(in: Self.root()).filter { $0.id != activeID && $0.id != preparing } }
        catch { message = "Can’t open the archive. Check storage and try again." }
    }

    func start() async {
        guard !recording, !asking else { return }
        asking = true
        message = nil
        defer { asking = false }
        let microphone = AVAudioApplication.shared
        if microphone.recordPermission == .undetermined {
            _ = await AVAudioApplication.requestRecordPermission()
        }
        guard microphone.recordPermission == .granted else {
            message = "Allow microphone access for Cantrip in Settings."
            return
        }
        await begin(fromShortcut: false)
    }

    func toggleFromShortcut() async throws {
        try await shortcuts.perform { try await self.toggle() }
    }

    private func toggle() async throws {
        // A press right after Stop starts the next note.
        await finishing?.value
        guard !asking else { throw ShortcutError("Cantrip is preparing the microphone.") }
        if recording {
            stop()
            await finishing?.value
        } else {
            asking = true
            defer { asking = false }
            switch AVAudioApplication.shared.recordPermission {
            case .granted: await begin(fromShortcut: true)
            case .denied: throw ShortcutError("Allow microphone access for Cantrip in Settings.")
            default: throw ShortcutError("Open Cantrip and tap Record to allow microphone access first.")
            }
        }
        if let message { throw ShortcutError(message) }
    }

    func stopActivity(token: String) async {
        guard token == activity.token else { return }
        if input == nil { captureID = nil }
        stop()
        await finishing?.value
    }

    // There is no input or audio session during idle. Once authorized, overlap
    // the protected directory with hardware startup. Only transfer a prepared,
    // stopped recorder to the main actor, where we install its delegate.
    @concurrent private static func destination() async throws -> Take {
        try Take.start(in: root())
    }

    @concurrent private static func prepare(_ note: Take) async throws -> sending AVAudioRecorder {
        let mic = try AVAudioRecorder(url: note.audio, settings: [
            AVFormatIDKey: kAudioFormatLinearPCM, AVSampleRateKey: 16_000,
            AVNumberOfChannelsKey: 1, AVLinearPCMBitDepthKey: 16,
            AVLinearPCMIsFloatKey: false, AVLinearPCMIsBigEndianKey: false,
        ])
        mic.isMeteringEnabled = true
        guard mic.prepareToRecord() else { throw NoteError.empty }
        try FileManager.default.setAttributes(
            [.protectionKey: FileProtectionType.completeUntilFirstUserAuthentication],
            ofItemAtPath: note.audio.path
        )
        return mic
    }

    private func finishTiming(_ event: StaticString) {
        guard let latency else { return }
        signposts.emitEvent(event)
        signposts.endInterval("Record to first audio", latency)
        self.latency = nil
    }

    private func begin(fromShortcut: Bool) async {
        message = nil
        latency = signposts.beginInterval("Record to first audio")
        // AudioRecordingIntent must have a visible activity before it captures.
        if fromShortcut && !activity.startShortcut() {
            activity.end()
            finishTiming("Activity unavailable")
            message = "Enable Live Activities for Cantrip, or open Cantrip and tap Record."
            return
        }
        stopPlayback()
        let id = UUID()
        captureID = id
        defer { preparing = nil }
        do {
            async let destination = Self.destination()
            try await session.activate(id, record: true)
            signposts.emitEvent("Audio session ready")
            let note = try await destination
            guard captureID == id else { throw CancellationError() }
            preparing = note.id
            async let route = session.route()
            let mic = try await Self.prepare(note)
            (source, buffer) = await route
            guard captureID == id, !Task.isCancelled else { throw CancellationError() }
            signposts.emitEvent("Writer ready")
            mic.delegate = self
            guard mic.record() else { throw NoteError.empty }
            signposts.emitEvent("Recorder started")
            watch = InputWatch()
            noSound = false
            started = ProcessInfo.processInfo.systemUptime
            lastSync = started
            seconds = 0
            lastAudioTime = 0
            lastActivity = 0
            receipt = RecordingEnd()
            meter.level = 0
            input = mic
            take = note
            open = nil
            recording = true
            if !fromShortcut {
                // Never make foreground audio wait for the Lock Screen.
                Task { @MainActor [weak self] in
                    await Task.yield()
                    guard let self, recording, captureID == id else { return }
                    await activity.startForeground()
                    guard recording, captureID == id else { return }
                    _ = activity.update(recorded: lastAudioTime, noSound: noSound)
                }
            }
            monitoring = Task { [weak self] in
                while !Task.isCancelled, self?.recording == true, self?.take == note {
                    self?.poll()
                    try? await Task.sleep(for: .milliseconds(33))
                }
            }
        } catch {
            finishTiming("Start failed")
            activity.end()
            captureID = nil
            await session.release(id)
            message = "Recording didn’t start. Check the microphone and available storage."
        }
    }

    private func poll() {
        guard let input else { return }
        guard input.isRecording else { stop(reason: .interrupted); return }
        input.updateMeters()
        let time = input.currentTime
        let peak = input.peakPower(forChannel: 0)
        let now = ProcessInfo.processInfo.systemUptime
        let silent = watch.observe(elapsed: now - started,
                                   recorded: time, peakDB: peak)
        if time > lastAudioTime {
            if lastAudioTime == 0 { finishTiming("First audio") }
            meter.level = silent ? 0 : InputWatch.level(average: input.averagePower(forChannel: 0), peak: peak)
        } else if silent {
            meter.level = 0
        }
        // A stalled recorder clock must not stall the Live Activity heartbeat.
        let refresh = silent != noSound || time.rounded(.down) != seconds || now - lastActivity >= 1
        lastAudioTime = max(lastAudioTime, time)
        if refresh {
            lastActivity = now
            if silent != noSound { noSound = silent }
            if seconds != time.rounded(.down) { seconds = time.rounded(.down) }
            guard activity.update(recorded: time, noSound: silent) else {
                stop(reason: .interrupted)
                return
            }
        }
        if now - lastSync >= 5 { checkpoint() }
    }

    /// Keep storage waits out of the meter and stop button paths. A late
    /// failure on an earlier note must never stop a new recording.
    private func checkpoint() {
        guard recording, let note = take, syncing == nil else { return }
        lastSync = ProcessInfo.processInfo.systemUptime
        syncing = Task { [weak self] in
            let result = await Task.detached(priority: .utility) { try note.checkpoint() }.result
            guard let self, take == note else { return }
            syncing = nil
            if case .failure = result { storageFailure() }
        }
    }

    private func storageFailure() {
        stop(reason: .storageFailed)
    }

    nonisolated func audioRecorderEncodeErrorDidOccur(_ recorder: AVAudioRecorder, error: Error?) {
        finished(recorder.url, .encoderFailed)
    }

    nonisolated func audioRecorderDidFinishRecording(_ recorder: AVAudioRecorder, successfully flag: Bool) {
        finished(recorder.url, flag ? .confirmed : .encoderFailed)
    }

    private nonisolated func finished(_ url: URL, _ result: RecordingStop) {
        Task { @MainActor [weak self] in
            guard let self, self.input?.url == url else { return }
            if self.recording {
                // An unsolicited end wasn't the user's Stop.
                self.stop(reason: result == .confirmed ? .interrupted : result)
            } else {
                self.resolve(result)
            }
        }
    }

    private func resolve(_ result: RecordingStop) {
        receipt.receive(result)
        let waiting = pending
        pending = nil
        waiting?.resume()
    }

    /// An interruption may omit the delegate callback. A callback that
    /// arrived before this task was scheduled is already in the receipt.
    private func awaitWriter(id: UUID) async {
        guard receipt.result == nil else { return }
        await withCheckedContinuation { reply in
            pending = reply
            Task { [weak self] in
                try? await Task.sleep(for: .seconds(2))
                if self?.captureID == id, self?.pending != nil { self?.resolve(.unconfirmed) }
            }
        }
    }

    func stop(reason: RecordingStop? = nil) {
        guard recording, let input, let note = take, let id = captureID else {
            if let reason { resolve(reason) }
            return
        }
        finishTiming("Stopped before first audio")
        monitoring?.cancel()
        monitoring = nil
        message = nil
        asking = true
        recording = false
        meter.level = 0
        let end = reason ?? (input.isRecording ? nil : RecordingStop.interrupted)
        let background = UIApplication.shared.beginBackgroundTask(withName: "Finish recording")
        let quantum = buffer
        if let end { resolve(end) }
        let duration = max(lastAudioTime, input.currentTime)
        input.stop()
        activity.end()
        finishing = Task {
            defer {
                if background != .invalid { UIApplication.shared.endBackgroundTask(background) }
                finishing = nil
                asking = false
            }
            await awaitWriter(id: id)
            await syncing?.value
            await session.release(id)
            let result = receipt.result ?? .unconfirmed
            let issue = await Task.detached(priority: .userInitiated) {
                note.finalize(result, recorded: duration, buffer: quantum)
            }.value
            self.input = nil
            captureID = nil
            take = nil
            syncing = nil
            reload()
            if let issue {
                message = issue.message
            } else {
                TranscriptionQueue.shared.enqueue(note, automatic: .current)
                open = note
            }
            Courier.shared.run()
        }
    }
}

private struct ShortcutError: LocalizedError {
    let errorDescription: String?
    init(_ message: String) { errorDescription = message }
}
