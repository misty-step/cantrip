import AVFAudio
import Foundation
import Speech

enum LocalSpeech {
    static func recognize(_ url: URL) async throws -> String {
        if SpeechTranscriber.isAvailable,
           let language = await SpeechTranscriber.supportedLocale(equivalentTo: .current) {
            let module = SpeechTranscriber(locale: language, preset: .transcription)
            return try await analyze(url, with: module, text: \.text)
        }
        // Apple's long-dictation module supports additional languages locally.
        if let language = await DictationTranscriber.supportedLocale(equivalentTo: .current) {
            let module = DictationTranscriber(locale: language, preset: .longDictation)
            return try await analyze(url, with: module, text: \.text)
        }
        throw NoteError.unavailable
    }

    private static func analyze<Module: SpeechModule>(
        _ url: URL, with module: Module, text: KeyPath<Module.Result, AttributedString>
    ) async throws -> String {
        if let request = try await AssetInventory.assetInstallationRequest(supporting: [module]) {
            try await request.downloadAndInstall()
        }
        try Task.checkCancellation()
        let analyzer = SpeechAnalyzer(modules: [module])
        let terms = Vocabulary.current.words.map(\.term)
        if !terms.isEmpty {
            let context = AnalysisContext()
            context.contextualStrings[.general] = terms
            try await analyzer.setContext(context)
        }
        let file = try AVAudioFile(forReading: url)
        try await analyzer.start(inputAudioFile: file, finishAfterFile: true)
        var transcript = ""
        for try await result in module.results where result.isFinal {
            transcript += String(result[keyPath: text].characters)
        }
        return transcript.trimmingCharacters(in: .whitespacesAndNewlines)
    }
}
