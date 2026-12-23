import SwiftUI

struct VocabularyView: View {
    @State private var words = Vocabulary.current.words
    @State private var term = ""
    @State private var heard = ""
    @State private var problem: String?
    private let account = Account.shared

    var body: some View {
        List {
            Section {
                TextField("Name or term", text: $term)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
                    .accessibilityIdentifier("vocabulary-term")
                TextField("Misheard as (optional)", text: $heard)
                    .textInputAutocapitalization(.never).autocorrectionDisabled()
                Button("Add word") { add() }
                    .disabled(term.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                if let problem { Text(problem).font(.detail).foregroundStyle(Color.cantrip) }
            } footer: {
                Text("Separate misheard spellings with commas. Example: Overmind, misheard as over mind.")
            }.listRowBackground(Color.surface)
            if !words.isEmpty {
                Section {
                    ForEach(words) { word in
                        VStack(alignment: .leading, spacing: 4) {
                            Text(word.term)
                            if !word.soundsLike.isEmpty {
                                Text("Misheard as \(word.soundsLike.joined(separator: ", "))")
                                    .font(.detail).foregroundStyle(Color.muted)
                            }
                        }
                    }.onDelete { offsets in
                        for at in offsets { Vocabulary.current.remove(words[at]) }
                        changed()
                    }
                } footer: {
                    Text(account.enrolled ? "These words are on all your devices." : "These words are saved on this iPhone.")
                }.listRowBackground(Color.surface)
            }
        }
        .font(.copy).foregroundStyle(Color.ink).textCase(nil)
        .scrollContentBackground(.hidden).background(Color.canvas)
        .navigationTitle("Vocabulary").navigationBarTitleDisplayMode(.inline)
        .toolbar { EditButton().disabled(words.isEmpty) }
        .onChange(of: account.lastSync) { words = Vocabulary.current.words }
    }

    private func add() {
        guard Vocabulary.current.add(term, soundsLike: heard) else {
            problem = "Use up to 64 characters. Cantrip keeps up to \(Vocabulary.limit) words."
            return
        }
        term = ""
        heard = ""
        changed()
    }

    private func changed() {
        problem = nil
        words = Vocabulary.current.words
        if account.enrolled { account.start() }
    }
}
