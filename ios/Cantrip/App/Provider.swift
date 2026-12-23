import AVFAudio
import Foundation
import Security
import os

/// What this iPhone sends to a provider for each new recording without asking
/// again. Both are off until a person turns them on here. Sync never does.
struct Automatic: Codable, Equatable, Sendable {
    static let speechKey = "inference.automatic.speech"
    static let cleanKey = "inference.automatic.clean"
    var speech = false
    var clean = false

    static var current: Automatic {
        let settings = UserDefaults.standard
        guard !settings.bool(forKey: Provider.localOnlyKey) else { return Automatic() }
        return Automatic(speech: settings.bool(forKey: speechKey), clean: settings.bool(forKey: cleanKey))
    }

    /// A backup carries settings to another iPhone, but not the folder of notes.
    /// Without this mark there, ask again before sending anything from it.
    static func keepHere(_ notes: URL) {
        let mark = notes.appending(path: "asked-here")
        guard !FileManager.default.fileExists(atPath: mark.path) else { return }
        for key in [speechKey, cleanKey] { UserDefaults.standard.removeObject(forKey: key) }
        try? Data().write(to: mark)
    }

    /// A recording keeps the choices it finished with, minus any turned off since.
    var allowed: Automatic {
        let now = Self.current
        return Automatic(speech: speech && now.speech, clean: clean && now.clean)
    }
}

/// A credential makes a destination available. A person selects it for one note,
/// or for every new recording.
enum Provider: String, CaseIterable, Sendable, Identifiable {
    static let localOnlyKey = "inference.onDeviceOnly"
    case gemini = "Gemini"
    case router = "OpenRouter"
    var id: Self { self }

    private var query: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword,
         kSecAttrService as String: "io.mistystep.cantrip.mobile.inference",
         kSecAttrAccount as String: rawValue]
    }

    private func check(_ key: String) throws {
        guard !key.isEmpty, key.utf8.allSatisfy({ (33...126).contains($0) }) else { throw Failure.rejected }
        switch self {
        case .gemini: guard !key.hasPrefix("sk-") else { throw Failure.rejected }
        case .router: guard !key.hasPrefix("AIza") && !key.hasPrefix("AQ.") else { throw Failure.rejected }
        }
    }

    func updateKey(_ input: String?) throws {
        guard let input else {
            let status = SecItemDelete(query as CFDictionary)
            guard status == errSecSuccess || status == errSecItemNotFound else { throw Failure.keychain }
            return
        }
        let key = input.trimmingCharacters(in: .whitespacesAndNewlines)
        try check(key)
        let fields = [kSecValueData as String: Data(key.utf8),
                      kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly] as [String: Any]
        var status = SecItemUpdate(query as CFDictionary, fields as CFDictionary)
        if status == errSecItemNotFound {
            status = SecItemAdd(query.merging(fields) { _, new in new } as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw Failure.keychain }
    }

    // No synced API keys on disk. A locked or unreadable Keychain must never
    // silently switch billing to a shared credential.
    private static let shared = OSAllocatedUnfairLock(initialState: [String:String]())

    static func replaceShared(_ values: [String:String]) {
        shared.withLock { $0 = values }
    }

    func key(localOnly: Bool = false) throws -> String {
        var query = query
        query[kSecReturnData as String] = true
        var result: CFTypeRef?
        let status = SecItemCopyMatching(query as CFDictionary, &result)
        if status == errSecItemNotFound, !localOnly, let value = Self.shared.withLock({ $0[rawValue] }) {
            try check(value)
            return value
        }
        guard status == errSecSuccess,
              let bytes = result as? Data, let value = String(data: bytes, encoding: .utf8), !value.isEmpty
        else { throw Failure.keychain }
        try check(value)
        return value
    }

    static var local: [Provider] { allCases.filter { (try? $0.key(localOnly: true)) != nil } }
    static var connected: [Provider] { allCases.filter { (try? $0.key()) != nil } }

    enum Failure: Error {
        case keychain, rejected, quota, incomplete, connection, unsupported, localOnly, off
        var detail: String {
            switch self {
            case .localOnly: "On-device processing only is enabled."
            case .off: "You turned off “Transcribe with Gemini”."
            case .unsupported: "Use Gemini for transcription or OpenRouter for editing."
            case .keychain: "Unlock your phone and check your key."
            case .rejected: "Check your API key."
            case .quota: "Check your balance or rate limit."
            case .incomplete: "The reply was incomplete."
            case .connection: "Check your connection or try later."
            }
        }
    }

    enum Input: Sendable {
        case audio(Data)
        case transcript(String, mode: EditMode, model: CloudEditModel)
    }

    func request(for input: Input, key: String, vocabulary: Vocabulary = .current) throws -> URLRequest {
        try check(key)
        var request: URLRequest
        let body: [String: Any]
        switch (self, input) {
        case (.gemini, .audio(let bytes)):
            let endpoint = "https://generativelanguage.googleapis.com/v1beta/models/gemini-transcribe-1:generateContent"
            guard let url = URL(string: endpoint) else { throw Failure.connection }
            request = URLRequest(url: url)
            request.setValue(key, forHTTPHeaderField: "x-goog-api-key")
            let audio = ["inline_data": ["mime_type": "audio/wav", "data": bytes.base64EncodedString()]]
            let terms = vocabulary.words.map(\.term)
            let speech: [String: [String]] = terms.isEmpty ? [:] : ["customVocabulary": terms]
            body = ["contents": [["parts": [audio]]],
                    "generationConfig": ["audioTranscriptionConfig": speech]]
        case (.router, .transcript(let text, let mode, let model)):
            guard let url = URL(string: "https://openrouter.ai/api/v1/chat/completions") else {
                throw Failure.connection
            }
            request = URLRequest(url: url)
            request.setValue("Bearer \(key)", forHTTPHeaderField: "Authorization")
            var reasoning: [String: Any] = ["exclude": true]
            if let effort = model.effort(for: mode) { reasoning["effort"] = effort }
            body = ["model": model.rawValue, "provider": ["data_collection": "deny"],
                    "reasoning": reasoning,
                    "messages": [["role": "system", "content": mode.instructions(spelling: vocabulary.hint)],
                                 ["role": "user", "content": try EditMode.source(text)]]]
        case (.router, .audio), (.gemini, .transcript):
            throw Failure.unsupported
        }
        request.httpMethod = "POST"
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        request.httpBody = try JSONSerialization.data(withJSONObject: body)
        return request
    }

    func read(_ data: Data, status: Int) throws -> String {
        switch status {
        case 403:
            if self == .router,
               let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
               let error = object["error"] as? [String: Any],
               let metadata = error["metadata"] as? [String: Any],
               metadata["limit_source"] as? String == "openrouter_key_limit" { throw Failure.quota }
            throw Failure.rejected
        case 401: throw Failure.rejected
        case 402, 429: throw Failure.quota
        case 200...299: break
        default: throw Failure.connection
        }
        guard let json = try JSONSerialization.jsonObject(with: data) as? [String: Any] else {
            throw Failure.incomplete
        }
        guard json["error"] == nil || json["error"] is NSNull else { throw Failure.incomplete }
        if self == .gemini, Self.silent(json) { return "" }
        let text: String
        switch self {
        case .gemini:
            guard let candidate = (json["candidates"] as? [[String: Any]])?.first,
                  candidate["finishReason"] as? String == "STOP",
                  let content = candidate["content"] as? [String: Any],
                  let parts = content["parts"] as? [[String: Any]] else { throw Failure.incomplete }
            text = parts.filter { $0["thought"] as? Bool != true }.compactMap { $0["text"] as? String }.joined()
        case .router:
            guard let choice = (json["choices"] as? [[String: Any]])?.first,
                  choice["finish_reason"] as? String == "stop",
                  choice["error"] == nil || choice["error"] is NSNull,
                  let message = choice["message"] as? [String: Any],
                  message["refusal"] == nil || message["refusal"] is NSNull,
                  let result = message["content"] as? String else { throw Failure.incomplete }
            text = result
        }
        let words = text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !words.isEmpty else { throw Failure.incomplete }
        return words
    }

    /// Gemini answers silence with one finished candidate, no content, and only
    /// the audio counted. A blocked or shortened reply looks different.
    private static func silent(_ json: [String: Any]) -> Bool {
        guard json["promptFeedback"] == nil, let candidates = json["candidates"] as? [[String: Any]],
              candidates.count == 1, candidates[0]["finishReason"] as? String == "STOP",
              candidates[0]["content"] == nil, let usage = json["usageMetadata"] as? [String: Any],
              let audio = usage["promptTokenCount"] as? Int, audio > 0 else { return false }
        return usage["totalTokenCount"] as? Int == audio && (usage["candidatesTokenCount"] as? Int ?? 0) == 0
    }

    private final class DirectOnly: NSObject, URLSessionTaskDelegate {
        func urlSession(_ session: URLSession, task: URLSessionTask,
                        willPerformHTTPRedirection response: HTTPURLResponse, newRequest request: URLRequest,
                        completionHandler: @escaping @Sendable (URLRequest?) -> Void) { completionHandler(nil) }
    }

    private static let session: URLSession = {
        let config = URLSessionConfiguration.ephemeral
        config.urlCache = nil
        config.httpCookieStorage = nil
        config.urlCredentialStorage = nil
        config.timeoutIntervalForRequest = 180
        return URLSession(configuration: config, delegate: DirectOnly(), delegateQueue: nil)
    }()

    func send(_ input: Input) async throws -> String {
        try Task.checkCancellation()
        // Recheck queued work and each audio chunk before accessing credentials.
        guard !UserDefaults.standard.bool(forKey: Self.localOnlyKey) else { throw Failure.localOnly }
        let request = try request(for: input, key: key())
        let (data, response) = try await Self.session.data(for: request)
        guard let http = response as? HTTPURLResponse else { throw Failure.connection }
        return try read(data, status: http.statusCode)
    }

    /// What came back for the parts sent so far, and the sample to continue from.
    struct Progress: Sendable {
        var words = [String]()
        var position: AVAudioFramePosition = 0
    }

    /// Each request carries at most three minutes of the recorder's mono PCM.
    /// Rewrap only the samples, excluding source file metadata and trailing chunks.
    static func transcribe(_ url: URL, from start: Progress = Progress(),
                           send: (Input) async throws -> String,
                           sent: (Progress) async -> Void = { _ in }) async throws -> String {
        let input = try AVAudioFile(forReading: url, commonFormat: .pcmFormatInt16, interleaved: true)
        let format = input.processingFormat
        guard format.sampleRate == 16_000, format.channelCount == 1, input.length > 0,
              let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 180 * 16_000)
        else { throw Failure.incomplete }
        var progress = start
        input.framePosition = start.position
        while input.framePosition < input.length {
            try Task.checkCancellation()
            try input.read(into: buffer)
            guard buffer.frameLength > 0, let samples = buffer.int16ChannelData else { throw Failure.incomplete }
            let size = buffer.frameLength * 2
            var wav = Data("RIFF".utf8)
            func append<T: FixedWidthInteger>(_ value: T) {
                withUnsafeBytes(of: value.littleEndian) { wav.append(contentsOf: $0) }
            }
            append(size + 36)
            wav.append(Data("WAVEfmt ".utf8))
            append(UInt32(16))
            append(UInt16(1))
            append(UInt16(1))
            append(UInt32(16_000))
            append(UInt32(32_000))
            append(UInt16(2))
            append(UInt16(16))
            wav.append(Data("data".utf8))
            append(size)
            wav.append(Data(bytes: samples[0], count: Int(size)))
            progress.words.append(try await send(.audio(wav)))
            progress.position = input.framePosition
            await sent(progress)
        }
        let words = progress.words.filter { !$0.isEmpty }
        guard !words.isEmpty else { throw Failure.incomplete }
        return words.joined(separator: "\n")
    }
}

/// A failed provider can only fall back to the device. Retry the entire input.
/// This handoff is deliberately absent from durable job receipts.
struct Processed: Sendable {
    let words: String
    let notice: String?

    /// Leaving Cantrip takes the keys away and can cut off a request. If `left`
    /// says so, an automatic request ends as cancelled and starts again later.
    static func run(provider: Provider?, left: @Sendable () async -> Bool = { false },
                    remote: @Sendable (Provider) async throws -> String,
                    local: @Sendable () async throws -> String) async throws -> Processed {
        try Task.checkCancellation()
        guard let provider else { return Processed(words: try await local(), notice: nil) }
        do {
            let words = try await remote(provider)
            try Task.checkCancellation()
            return Processed(words: words, notice: "\(provider.rawValue) completed this version.")
        } catch is CancellationError {
            throw CancellationError()
        } catch {
            try Task.checkCancellation()
            if error is URLError || error as? Provider.Failure == .keychain, await left() { throw CancellationError() }
            let reason = error as? Provider.Failure ?? .connection
            let stopped = reason == .off || reason == .localOnly
            let failure = "\(provider.rawValue) \(stopped ? "stopped" : "failed"). \(reason.detail)"
            do {
                return Processed(words: try await local(), notice: "Finished on this iPhone. \(failure)")
            } catch let error as EditError {
                throw EditError.unavailable("\(failure) \(error.localizedDescription)")
            }
        }
    }
}

/// The OpenRouter model for one edit. The permission alert names exactly what is sent.
struct CloudEditModel: Hashable, Sendable {
    let rawValue: String
    var chosenEffort: String?

    static let helium = CloudEditModel(rawValue: "google/gemini-helium")
    static let terra = CloudEditModel(rawValue: "openai/gpt-6.1-terra")
    static let choices = [helium, terra]

    var name: String? {
        switch rawValue {
        case Self.helium.rawValue: "Gemini Helium"
        case Self.terra.rawValue: "GPT-6.1 Terra"
        default: nil
        }
    }

    var label: String { name.map { "\($0) (\(rawValue))" } ?? rawValue }

    /// Edits need little reasoning, and these two models do a lot of it unless
    /// told otherwise. "default" is another device leaving it to the model.
    func effort(for mode: EditMode) -> String? {
        if let chosenEffort { return chosenEffort == "default" ? nil : chosenEffort }
        switch rawValue {
        case Self.helium.rawValue: return "minimal"
        case Self.terra.rawValue: return mode == .clean ? "none" : "minimal"
        default: return nil
        }
    }

    static func chosen(for mode: EditMode) -> CloudEditModel {
        resolve(UserDefaults.standard.string(forKey: "inference.\(mode.rawValue)") ?? "", for: mode)
    }

    /// A model picked on this iPhone wins. Otherwise use the one chosen on another device.
    static func resolve(_ picked: String, for mode: EditMode, vocabulary: Vocabulary = .current) -> CloudEditModel {
        if let own = choices.first(where: { $0.rawValue == picked }) { return own }
        guard let shared = vocabulary.model(for: mode.rawValue) else { return .helium }
        return CloudEditModel(rawValue: shared.name, chosenEffort: shared.effort)
    }
}
