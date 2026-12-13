import AVFAudio
import Foundation
import Speech

enum LocalSpeech {
    static func recognize(_ url: URL) async throws -> String {
        guard SpeechTranscriber.isAvailable, let language = await SpeechTranscriber
            .supportedLocale(equivalentTo: Locale.current) else { throw NoteError.unavailable }
        let transcriber = SpeechTranscriber(locale: language, preset: .transcription)
        if let request = try await AssetInventory.assetInstallationRequest(supporting: [transcriber]) {
            try await request.downloadAndInstall()
        }
        try Task.checkCancellation()
        let analyzer = SpeechAnalyzer(modules: [transcriber])
        let file = try AVAudioFile(forReading: url)
        try await analyzer.start(inputAudioFile: file, finishAfterFile: true)
        var transcript = ""
        for try await result in transcriber.results where result.isFinal {
            transcript += String(result.text.characters)
        }
        return transcript.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
