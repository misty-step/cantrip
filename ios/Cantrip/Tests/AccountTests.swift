import Foundation
#if canImport(Vision)
    import Vision
#endif

@main enum AccountTests {
    static func checkQR(_ code: String) throws {
        let unrelated = ["https://example.invalid", String(code.dropLast()), ""]
        precondition(Scan.candidate(in: unrelated) == nil)
        precondition(Scan.candidate(in: unrelated + [code]) == code)
        #if canImport(Vision)
            // Use the real symbol with a white margin like the account view.
            guard let qr = Scan(code: code).qrImage(),
                let screen = CGContext(data: nil, width: 496, height: 496, bitsPerComponent: 8, bytesPerRow: 0,
                    space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue)
            else { fatalError("Could not render QR") }
            screen.setFillColor(gray: 1, alpha: 1)
            screen.fill(CGRect(x: 0, y: 0, width: 496, height: 496))
            screen.interpolationQuality = .none
            screen.draw(qr, in: CGRect(x: 24, y: 24, width: 448, height: 448))
            guard let image = screen.makeImage() else { fatalError("Missing QR") }
            let reader = VNDetectBarcodesRequest()
            reader.symbologies = [.qr]
            try VNImageRequestHandler(cgImage: image).perform([reader])
            let values = reader.results?.compactMap(\.payloadStringValue) ?? []
            precondition(Scan.candidate(in: unrelated + values) == code)
            print("PASS QR optical round trip")
        #endif
    }

    @MainActor static func main() async throws {
        let sample = SharedNote(id: "sample", date: Date(), audio: [], size: 45, texts: [
            "raw-00000002.txt": "New source", "subject-raw-00000002.txt": "New note",
            "raw-00000001.txt": "First source", "elevate-00000001-00000001.txt": "Old edit",
            "clean-00000002-00000001.txt": "Clean", "clean-00000002-00000002.txt": "New edit",
        ])
        precondition(sample.title == "New note" && sample.matches("first SOURCE") && !sample.matches("absent"))
        precondition(sample.versions == ["raw-00000002.txt", "clean-00000002-00000002.txt",
                                       "clean-00000002-00000001.txt", "raw-00000001.txt", "elevate-00000001-00000001.txt"])
        precondition(sample.label(sample.versions[1]) == "Clean · 2")
        print("PASS transcript order, title and earlier edit search")
        guard CommandLine.arguments.count == 2 else { return }
        let scratch = URL(fileURLWithPath: CommandLine.arguments[1])
        let first = PeerClient(base: scratch.appending(path: "a"))
        let second = PeerClient(base: scratch.appending(path: "b"))
        let third = PeerClient(base: scratch.appending(path: "c"))
        let start = try first.request("create")
        precondition(start.enrolled && start.send == "off")
        try pair(first, second)
        try pair(second, third)
        print("PASS Swift to Rust: either device pairs another, one-time codes, confirmation required")
        let made = try second.request("key")
        guard let key = made.key, let member = made.signin else { fatalError("Missing sign-in key") }
        try checkQR(key)
        let alone = PeerClient(base: scratch.appending(path: "d"))
        let entered = try alone.request("pair", key)
        precondition(entered.enrolled && !entered.joining && entered.signin == member && entered.key == nil)
        _ = try alone.request("revoke", member)
        precondition((try? PeerClient(base: scratch.appending(path: "e")).request("pair", key)) == nil)
        _ = try first.request("revoke", entered.device)
        precondition((try? alone.request("sync")) == nil)
        print("PASS Swift to Rust: a sign-in key joins alone and stops when removed")

        for name in ["OpenRouter", "Gemini"] {
            let placeholder = UUID().uuidString
            _ = try second.request("share", name, key: placeholder)
            let remote = try first.request("sync")
            precondition(remote.credentials[name] == placeholder)
            _ = try third.request("unshare", name)
            let cleared = try second.request("sync")
            precondition(cleared.credentials.isEmpty)
        }
        print("PASS Swift to Rust: encrypted synthetic key retrieval and removal by another device")
        try exerciseVocabulary([first, second, third])
        try exerciseLibrary(first, second)

        let model = Account(base: first.base)
        precondition(!model.loaded && model.session == nil)
        model.start()
        await model.waitForWork()
        precondition(model.enrolled && model.paired && model.problem == nil && model.loaded)
        let opened = model.session!
        // Leaving the app forgets the keys, even when a sync finishes afterwards.
        model.start()
        model.suspend()
        precondition(!model.loaded)
        await model.waitForWork()
        precondition(!model.loaded && model.session == nil && model.keys.isEmpty)
        model.start()
        await model.waitForWork()
        precondition(model.loaded && model.session != opened)
        // Storage that can't be opened has no keys. A recording must not wait for them.
        let unreadable = first.base.appending(path: "unreadable", directoryHint: .isDirectory)
        try FileManager.default.createDirectory(at: unreadable, withIntermediateDirectories: true)
        try Data().write(to: unreadable.appending(path: "Account"))
        let broken = Account(base: unreadable)
        broken.start()
        await broken.waitForWork()
        precondition(broken.loaded && broken.problem != nil)
        // A failure that arrives after leaving the app changes nothing.
        broken.start()
        broken.suspend()
        await broken.waitForWork()
        precondition(!broken.loaded)
        print("PASS Swift presentation knows when shared keys are away")
        _ = try second.request("share", "Gemini", key: UUID().uuidString)
        model.start()
        await model.waitForWork()
        precondition(model.keys == ["Gemini"])
        // Nothing answers, then a page from a network in between.
        let environment = ProcessInfo.processInfo.environment
        for port in ["1", environment["CANTRIP_BLOCKED_PORT"]!] {
            setenv("CANTRIP_TEST_PORT", port, 1)
            model.start()
            await model.waitForWork()
            precondition(model.problem != nil && model.enrolled && model.keys == ["Gemini"])
        }
        setenv("CANTRIP_TEST_PORT", environment["CANTRIP_TEST_PORT"]!, 1)
        print("PASS Swift presentation keeps shared keys through an outage")
        try await exerciseCourier(model, first.base, second)
        let remaining = try second.request("revoke", start.device)
        precondition(remaining.devices.count == 2 && !remaining.devices.contains(start.device))
        model.start()
        await model.waitForWork()
        precondition(!model.enrolled && !model.paired && model.problem != nil)
        precondition(model.notes.isEmpty && model.keys.isEmpty && model.downloads.isEmpty)
        print("PASS Swift presentation clears the removed device")
        _ = try third.request("share", "Gemini", key: UUID().uuidString)
        let rotated = try second.request("sync")
        precondition(rotated.keys == ["Gemini"])
        _ = try third.request("destroy")
        precondition((try? second.request("sync")) == nil)
        print("PASS Swift to Rust: original device revoked, remaining peers sync, deletion ends access")
    }

    /// A pretend phone in a pocket. The service, encryption and files are real.
    @MainActor final class Pocket {
        var closed = true, recording = false, working = false
        var wakes = [TimeInterval](), rests = 0, held = 0, ended = 0, resumed = 0
        var expired: (@MainActor () -> Void)?
        var phone: Courier.Phone {
            Courier.Phone(
                closed: { self.closed }, recording: { self.recording }, resume: { self.resumed += 1 },
                working: { self.working },
                hold: { expired in
                    self.held += 1
                    self.expired = expired
                    return { self.held -= 1 }
                },
                wake: { self.wakes.append($0) }, rest: { self.rests += 1 })
        }
    }

    @MainActor static func exerciseCourier(_ account: Account, _ base: URL, _ other: PeerClient) async throws {
        let port = ProcessInfo.processInfo.environment["CANTRIP_TEST_PORT"]!
        let suite = "courier-\(UUID().uuidString)"
        let settings = UserDefaults(suiteName: suite)!
        defer { settings.removePersistentDomain(forName: suite) }
        let pocket = Pocket()
        account.closed = { pocket.closed }
        defer { account.closed = { false } }
        account.suspend()
        let courier = Courier(account: account, phone: pocket.phone, settings: settings)
        func turn(lasting: Bool = false) async throws {
            let before = pocket.ended
            courier.run(lasting: lasting) { pocket.ended += 1 }
            try await ended(before + 1)
        }
        func ended(_ count: Int) async throws {
            let deadline = ContinuousClock.now + .seconds(10)
            while pocket.ended < count {
                precondition(ContinuousClock.now < deadline, "The courier never came back")
                try await Task.sleep(for: .milliseconds(5))
            }
            precondition(pocket.held == 0 && !account.loaded && account.keys.isEmpty)
        }
        func record(_ stamp: Int, _ words: String?) throws -> URL {
            let source = base.appending(path: "archive/1697445513059-1-0/audio.wav")
            let folder = base.appending(path: "archive/\(stamp)-1-0")
            try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
            try FileManager.default.copyItem(at: source, to: folder.appending(path: "audio.wav"))
            if let words { try Data(words.utf8).write(to: folder.appending(path: "raw.txt")) }
            try Data().write(to: folder.appending(path: "captured"))
            return folder
        }
        func received(_ words: String) throws -> Int {
            try other.request("sync").notes.filter { $0.texts.values.contains(words) }.count
        }
        func expect(_ words: String, _ copies: Int, line: Int = #line) throws {
            let found = try received(words)
            guard found == copies else { fatalError("Line \(line): \(found) copies of \(words)") }
        }

        // With nothing to send, it asks iOS for nothing.
        try await turn()
        precondition(pocket.wakes.isEmpty && pocket.rests == 0 && pocket.resumed == 1)

        // A note saved from a locked phone goes at once, and once.
        _ = try record(1_797_000_000_001, "From the pocket")
        try await turn()
        try await turn()
        try expect("From the pocket", 1)
        precondition(pocket.wakes.isEmpty)

        // Without a connection it asks to be woken, less often each time.
        setenv("CANTRIP_TEST_PORT", "1", 1)
        _ = try record(1_797_000_000_002, "Out of reach")
        for _ in 0..<7 { try await turn() }
        precondition(pocket.wakes == [0, 60, 300, 900, 3600, 14400, 14400])
        setenv("CANTRIP_TEST_PORT", port, 1)
        try expect("Out of reach", 0)
        try await turn(lasting: true)
        try expect("Out of reach", 1)
        precondition(pocket.rests == 1 && pocket.wakes.count == 7)

        // The transcript arrives while it waits. The previous note didn't.
        pocket.working = true
        let slow = try record(1_797_000_000_003, nil)
        _ = try record(1_797_000_000_004, "Ready first")
        var before = pocket.ended
        courier.run { pocket.ended += 1 }
        courier.run { pocket.ended += 1 }
        while try received("Ready first") == 0 { try await Task.sleep(for: .milliseconds(20)) }
        precondition(pocket.held == 1 && pocket.ended == before)
        try Data("Slow words".utf8).write(to: slow.appending(path: "raw.txt"))
        pocket.working = false
        courier.changed()
        try await ended(before + 2)
        try expect("Slow words", 1)
        precondition(pocket.wakes.count == 7)

        // iOS ends the time while words are still on the way.
        pocket.working = true
        let long = try record(1_797_000_000_005, nil)
        before = pocket.ended
        courier.run { pocket.ended += 1 }
        try await Task.sleep(for: .milliseconds(300))
        pocket.expired?()
        try await ended(before + 1)
        precondition(pocket.wakes.count == 8 && pocket.wakes.last == 0)
        try Data("Long words".utf8).write(to: long.appending(path: "raw.txt"))
        pocket.working = false
        courier.changed()
        try await turn()
        try expect("Long words", 1)
        precondition(pocket.wakes.count == 8 && pocket.rests == 2)

        // Nothing goes during a recording, and nothing runs on an open screen.
        _ = try record(1_797_000_000_006, "Later")
        pocket.recording = true
        try await turn()
        pocket.recording = false
        pocket.closed = false
        courier.run { pocket.ended += 1 }
        try expect("Later", 0)
        precondition(pocket.wakes.count == 8)
        pocket.closed = true
        try await turn()
        try expect("Later", 1)

        // The sound goes after an outage, but transcription pauses again. Then
        // it still wakes for the words, soon, and not only hours later.
        setenv("CANTRIP_TEST_PORT", "1", 1)
        let walk = try record(1_797_000_000_007, nil)
        try Data(#"{"previous":""}"#.utf8).write(to: walk.appending(path: "transcription.json"))
        func settle(_ folder: URL) throws {
            let old = [FileAttributeKey.modificationDate: Date(timeIntervalSinceNow: -900)]
            try FileManager.default.setAttributes(old, ofItemAtPath: folder.appending(path: "captured").path)
        }
        try settle(walk)
        for _ in 0..<5 { try await turn() }
        setenv("CANTRIP_TEST_PORT", port, 1)
        let rests = pocket.rests
        pocket.wakes = []
        try await turn()
        try expect("Audio recording", 1)
        precondition(pocket.wakes == [0] && pocket.rests == rests)
        for _ in 0..<2 { try await turn() }
        precondition(pocket.wakes == [0, 60, 300] && pocket.rests == rests)
        try Data("Words of the walk".utf8).write(to: walk.appending(path: "raw.txt"))
        try FileManager.default.removeItem(at: walk.appending(path: "transcription.json"))
        try await turn()
        try expect("Words of the walk", 1)
        try expect("Audio recording", 0)
        precondition(pocket.wakes.count == 3 && pocket.rests == rests + 1)

        // A silent one that went before anyone listened goes away again.
        let quiet = try record(1_797_000_000_008, nil)
        try settle(quiet)
        try await turn()
        try expect("Audio recording", 1)
        try Data(#"{"previous":"","failure":"noWords"}"#.utf8).write(to: quiet.appending(path: "transcription.json"))
        try await turn()
        try expect("Audio recording", 0)
        precondition(pocket.rests == rests + 2)

        // What iOS was asked for ends once an open Cantrip has sent it all.
        setenv("CANTRIP_TEST_PORT", "1", 1)
        _ = try record(1_797_000_000_009, "Sent by hand")
        try await turn()
        setenv("CANTRIP_TEST_PORT", port, 1)
        pocket.closed = false
        courier.opened()
        account.start()
        await account.waitForWork()
        try expect("Sent by hand", 1)
        pocket.closed = true
        account.suspend()
        try await turn()
        precondition(pocket.rests == rests + 3)
        let all = try other.request("sync").notes
        precondition(Set(all.map(\.id)).count == all.count && all.count == 9)
        print("PASS courier: closed, locked, offline, woken, cut off and recording. Each note arrives once")
    }

    static func pair(_ inviter: PeerClient, _ joining: PeerClient) throws {
        guard let code = try inviter.request("pair").code else { fatalError("Missing pairing code") }
        try checkQR(code)
        let join = try joining.request("pair", code)
        let other = PeerClient(base: joining.base.appending(path: "other"))
        precondition((try? other.request("pair", code)) == nil)
        let pending = try joining.request("status")
        precondition(pending.joining && !pending.enrolled)
        guard let fingerprint = try inviter.request("status").fingerprint else { fatalError("Missing fingerprint") }
        precondition(join.fingerprint == fingerprint && pending.fingerprint == fingerprint)
        precondition((try? inviter.request("approve", "mismatch")) == nil)
        _ = try inviter.request("approve", fingerprint)
        let active = try joining.request("sync")
        precondition(active.enrolled && !active.joining && active.send == "off")
    }

    static func exerciseVocabulary(_ peers: [PeerClient]) throws {
        let stores = peers.map { Vocabulary(base: $0.base) }
        let studio = [("Supercortex", "super cortex"), ("Overmind", "over mind"),
                      ("Manaburn", "mana burn"), ("Misty Step", "misty stepp")]
        for (at, word) in studio.enumerated() {
            precondition(stores[at % 3].add(word.0, soundsLike: word.1))
            _ = try peers[at % 3].sync(stores[at % 3])
        }
        for (peer, store) in zip(peers, stores) {
            _ = try peer.sync(store)
            precondition(Set(store.words.map(\.term)) == Set(studio.map(\.0)))
            precondition(store.corrected("Over mind runs super cortex, not mana burning. MANA BURN at misty stepp.")
                == "Overmind runs Supercortex, not mana burning. Manaburn at Misty Step.")
            precondition(store.hint.contains("Misty Step"))
        }
        stores[2].remove(Word(term: "manaburn"))
        for at in [2, 0, 1] { _ = try peers[at].sync(stores[at]) }
        precondition(stores.allSatisfy { $0.words.count == 3 && !$0.hint.contains("Manaburn") })
        precondition(stores[0].add("Manaburn"))
        for at in [0, 1, 2] { _ = try peers[at].sync(stores[at]) }
        precondition(stores.allSatisfy { $0.words.count == 4 })

        // A desktop's model choice arrives here, and only for its provider.
        let choices = try JSONDecoder().decode([String: Shared].self, from: Data(#"""
            {"config/post_processing.model":"one/clean","config/post_processing.reasoning_effort":"low",
             "config/post_processing.elevate_selection":"gemini:flash","pref/typing_wpm":70,"vocab/odd":7}
            """#.utf8))
        stores[0].receive(choices, sent: stores[0].sending!)
        precondition(stores[0].words.count == 4)
        let clean = stores[0].model(for: "clean")
        precondition(clean?.name == "one/clean" && clean?.effort == "low" && stores[0].model(for: "elevate") == nil)
        print("PASS vocabulary: added, corrected, removed and restored by any device")
    }

    static func exerciseLibrary(_ sender: PeerClient, _ receiver: PeerClient) throws {
        let folder = sender.base.appending(path: "archive/1697445513059-1-0")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        var wav = Data("RIFF".utf8)
        func append<T: FixedWidthInteger>(_ number: T) {
            var n = number.littleEndian
            withUnsafeBytes(of: &n) { wav.append(contentsOf: $0) }
        }
        append(UInt32(640036))
        wav.append(Data("WAVEfmt ".utf8))
        append(UInt32(16)); append(UInt16(1)); append(UInt16(1))
        append(UInt32(16000)); append(UInt32(32000)); append(UInt16(2)); append(UInt16(16))
        wav.append(Data("data".utf8))
        append(UInt32(640000))
        wav.append(Data(count: 640000))
        try wav.write(to: folder.appending(path: "audio.wav"))
        try Data("Raw words".utf8).write(to: folder.appending(path: "raw.txt"))
        try Data("Excluded".utf8).write(to: folder.appending(path: "processing.json"))
        _ = try sender.request("send", "all")
        _ = try sender.request("sync")
        let incomplete = try receiver.request("sync")
        precondition(incomplete.notes.isEmpty)
        try Data().write(to: folder.appending(path: "captured"))
        _ = try sender.request("send", "new")
        _ = try sender.request("sync")
        let excluded = try receiver.request("sync")
        precondition(excluded.notes.isEmpty)
        _ = try sender.request("send", "all")
        _ = try sender.request("sync")
        let before = try sender.request("status")
        _ = try sender.request("sync")
        let after = try sender.request("status")
        precondition(before.used == after.used && before.limit == 100_000_000_000)
        let notes = try receiver.request("sync").notes
        precondition(notes.count == 1 && notes[0].title == "Raw words" && notes[0].texts.count == 1)
        guard let path = try receiver.request("audio", notes[0].id).path else { fatalError("Missing WAV") }
        let audio = try Data(contentsOf: URL(fileURLWithPath: path))
        precondition(audio == wav && notes[0].audio.count > 1)
        try Data("Edited words".utf8).write(to: folder.appending(path: "final.txt"))
        _ = try sender.request("sync")
        let updated = try receiver.request("sync").notes
        precondition(updated.count == 1 && updated.first?.title == "Edited words")
        print("PASS Swift to Rust: completed-only, opt-in date, retry, transcript update and byte-identical WAV")
    }
}
