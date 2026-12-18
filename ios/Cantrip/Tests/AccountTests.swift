import AVFAudio
import Foundation
import Vision

@main enum AccountTests {
    // Round-trip the Mac's real symbol through an optical decoder. Use a
    // white margin like the account view. Never print an invitation.
    static func checkQR(_ id: String) throws {
        let original = Scan(id: id)
        guard let qr = original.qrImage(),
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
        let unrelated = ["https://example.invalid", String(original.code.dropLast()), ""]
        precondition(Scan.candidate(in: unrelated) == nil)
        let values = reader.results?.compactMap(\.payloadStringValue) ?? []
        guard let code = Scan.candidate(in: unrelated + values) else { fatalError("QR unreadable") }
        let decoded = try Scan(code: code)
        precondition(decoded.code == original.code && decoded.challenge == original.challenge)
        precondition(decoded.fingerprint(id) == original.fingerprint(id))
        print("PASS Mac QR image decoded, unrelated codes ignored, claim and fingerprint match")
    }

    static func main() async throws {
        let seed = Seal.random()
        let id = Seal.random().hexString
        try checkQR(id)
        let a = Seal(id: id, secret: seed)
        let box = try a.encrypt(seed, "key/Gemini")
        let plain = try a.decrypt(box, "key/Gemini")
        precondition(plain == seed)
        precondition((try? a.decrypt(box, "key/OpenRouter")) == nil)
        precondition((try? Seal(id: Seal.random().hexString, secret: seed).decrypt(box, "key/Gemini")) == nil)
        precondition((try? a.decrypt(Data(box.dropLast()), "key/Gemini")) == nil)
        precondition((try? Scan(code: "https://example.invalid")) == nil)
        print("PASS authenticated encryption, account and provider binding, damaged ciphertext, invalid scan")
        let sample = SharedNote(id: id, date: Date(), audio: [], size: 45, texts: [
            "raw-00000002.txt": "New source", "subject-raw-00000002.txt": "New note",
            "raw-00000001.txt": "First source", "elevate-00000001-00000001.txt": "Old edit",
            "clean-00000002-00000001.txt": "Clean", "clean-00000002-00000002.txt": "New edit",
        ])
        precondition(sample.title == "New note" && sample.matches("first SOURCE") && !sample.matches("absent"))
        precondition(sample.versions == ["raw-00000002.txt", "clean-00000002-00000002.txt",
                                       "clean-00000002-00000001.txt", "raw-00000001.txt", "elevate-00000001-00000001.txt"])
        precondition(sample.label(sample.versions[1]) == "Clean · 2")
        print("PASS latest raw transcript, revision order, title and earlier edit search")
        guard CommandLine.arguments.count == 2 else { return }
        let fixture = URL(fileURLWithPath: CommandLine.arguments[1])
        let invite = try String(contentsOf: fixture, encoding: .utf8)
        let owner = Login(id: Seal.digest(invite))
        _ = try await Wire.call(Request(id: owner.id, op: "create", tokenHash: owner.device), token: invite)
        do {
            try await exercise(owner, fixture.deletingLastPathComponent())
            _ = try await owner.send("destroy")
        } catch {
            _ = try? await owner.send("destroy")
            throw error
        }
        do {
            _ = try await owner.send("state")
            fatalError()
        } catch LinkFailure.denied {}
        print("PASS deleted synthetic account, existing device denied")
    }

    static func exercise(_ owner: Login, _ scratch: URL) async throws {
        let qr = Scan(id: owner.id)
        let scan = try Scan(code: qr.code)
        let phone = Login(id: scan.id, owner: false)
        _ = try await owner.send("pair", hash: Seal.digest(qr.challenge))
        let claim = Request(id: phone.id, op: "join", tokenHash: phone.device)
        _ = try await Wire.call(claim, token: scan.challenge)
        do {
            _ = try await Wire.call(claim, token: scan.challenge)
            fatalError()
        } catch LinkFailure.denied {}
        do {
            _ = try await phone.send("state")
            fatalError()
        } catch LinkFailure.denied {}
        let status = try await owner.send("state")
        guard let waiting = status.waiting else { throw LinkFailure.denied }
        precondition(scan.fingerprint(phone.device) == qr.fingerprint(waiting))
        _ = try await owner.send("approve", hash: waiting, value: qr.seal.encrypt(owner.root, "join/" + waiting))
        let state = try await phone.send("state")
        let root = try scan.seal.decrypt(state.envelope, "join/" + phone.device)
        precondition(state.credentials?.isEmpty == true && state.peer == phone.device)
        let other = Login(id: phone.id, token: phone.token, root: root, owner: false)
        print("PASS approval, QR reuse denied, identical comparison codes, initial sharing off")
        for name in ["OpenRouter", "Gemini"] {
            let fake = Seal.random()
            _ = try await owner.send(
                "share", hash: phone.device, name: name, value: owner.seal.encrypt(fake, "key/" + name))
            let cloud = try await other.send("state")
            let bytes = try other.seal.decrypt(cloud.credentials?[name], "key/" + name)
            precondition(bytes == fake)
            _ = try await owner.send("share", hash: phone.device, name: name)
        }
        print("PASS encrypted synthetic key retrieval and removal for both providers")
        let base = scratch.appending(path: UUID().uuidString)
        let fm = FileManager.default
        try fm.createDirectory(at: base, withIntermediateDirectories: false)
        defer { try? fm.removeItem(at: base) }
        for login in [owner, other] {
            let dir = base.appending(path: login.owner ? "archive/1797445513059-1-0" : "Takes/" + UUID().uuidString)
            try fm.createDirectory(at: dir, withIntermediateDirectories: true)
            let audio = dir.appending(path: "audio.wav")
            let format = AVAudioFormat(standardFormatWithSampleRate: 16000, channels: 1)!
            let samples = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: 160000)!
            samples.frameLength = samples.frameCapacity
            samples.floatChannelData![0].initialize(repeating: 0, count: Int(samples.frameLength))
            let file = try AVAudioFile(forWriting: audio, settings: format.settings)
            try file.write(from: samples)
            file.close()
            let text = dir.appending(path: login.owner ? "raw.txt" : "raw-00000001.txt")
            try Data("Example text".utf8).write(to: text)
            try Data("Excluded".utf8).write(to: dir.appending(path: "processing.json"))
            let source = LibrarySync(login: login, base: base)
            let sink = LibrarySync(login: login.owner ? other : owner, base: base)
            try await source.publish(since: .distantPast, peer: phone.device)
            let incomplete = try await sink.inbox()
            precondition(incomplete.isEmpty)
            try Data().write(to: dir.appending(path: "captured"))
            try await source.publish(since: .distantFuture, peer: phone.device)
            let excluded = try await sink.inbox()
            precondition(excluded.isEmpty)
            try await source.publish(since: .distantPast, peer: phone.device)
            let before = try await login.send("state")
            try await source.publish(since: .distantPast, peer: phone.device)
            let after = try await login.send("state")
            precondition(after.used == before.used)
            let notes = try await sink.inbox()
            precondition(notes.count == 1 && notes[0].title == "Example text" && notes[0].texts.count == 1)
            let downloaded = try await sink.download(notes[0])
            let a = try Data(contentsOf: downloaded)
            let b = try Data(contentsOf: audio)
            precondition(a == b && notes[0].audio.count > 1)
            try Data("Updated".utf8).write(to: text)
            try await source.publish(since: .distantPast, peer: phone.device)
            let updated = try await sink.inbox()
            precondition(updated.count == 1 && updated.first?.title == "Updated")
            print(
                "PASS completed-only, opt-in date, retry, transcript update and byte-identical WAV",
                login.owner ? "Mac to phone" : "phone to Mac")
        }
        #if ACCOUNT_TEST
            try await checkUnlink(owner, base)
        #else
            _ = try await owner.send("unlink")
        #endif
        do {
            _ = try await phone.send("state")
            fatalError()
        } catch LinkFailure.denied {}
        print("PASS unlinked device denied")
    }

    #if ACCOUNT_TEST
        @MainActor static func checkUnlink(_ owner: Login, _ base: URL) async throws {
            let mac = Account(base: base)
            let secondView = Account(base: base)
            try await mac.loadFixture(owner)
            try await secondView.loadFixture(owner)
            precondition(mac.paired && !mac.notes.isEmpty && !secondView.notes.isEmpty)
            mac.disconnect(.removePhone)
            await mac.waitForWork()
            precondition(!mac.paired && mac.notes.isEmpty && mac.problem == nil)
            try await secondView.loadFixture(owner)
            precondition(!secondView.paired && secondView.notes.isEmpty)
            try await mac.loadFixture(owner)
            precondition(mac.notes.isEmpty && mac.keys.isEmpty && mac.downloads.isEmpty)
            print("PASS unlink clears both active views and the next refresh keeps them empty")
        }
    #endif
}
