import Foundation
#if canImport(FoundationNetworking)
    import FoundationNetworking
#endif
#if canImport(CoreImage)
    import CoreImage.CIFilterBuiltins
#endif

struct Scan: Sendable {
    let code: String

    // Filter unrelated camera results. Rust validates and consumes the invitation.
    static func candidate(in values: [String]) -> String? {
        values.first { value in
            guard value.utf8.count < 256 else { return false }
            let parts = value.split(separator: ".", omittingEmptySubsequences: false)
            if parts[0] == "CANTRIPKEY1" {
                return parts.count == 4 && parts[1].count == 64 && parts[1].allSatisfy(\.isHexDigit)
                    && parts[2...].allSatisfy { Data(base64Encoded: String($0))?.count == 32 }
            }
            return parts.count == 4 && parts[0] == "CANTRIP2"
                && parts[1].count == 64 && parts[3].count == 64
                && parts[1].allSatisfy(\.isHexDigit) && parts[3].allSatisfy(\.isHexDigit)
                && Data(base64Encoded: String(parts[2]))?.count == 32
        }
    }

    #if canImport(CoreImage)
        func qrImage() -> CGImage? {
            let filter = CIFilter.qrCodeGenerator()
            filter.message = Data(code.utf8)
            filter.correctionLevel = "M"
            guard let image = filter.outputImage else { return nil }
            return CIContext().createCGImage(image, from: image.extent)
        }
    #endif
}

struct PeerState: Decodable, Sendable {
    let enrolled, joining: Bool
    let device, send: String
    let devices, keys: [String]
    let labels: [String: String]
    let used, limit: Int
    let code, fingerprint, path, signin, key: String?
    let unsent: String?
    let more: Bool?
    let notes: [SharedNote]
    let credentials: [String: String]
    #if os(iOS) || ACCOUNT_TEST
        let settings: [String: Shared]?
    #endif
}

struct PeerError: Decodable, Error {
    let error: String
    static let unavailable = PeerError(error: "Sync paused. Check your connection and try again.")
}

struct PeerClient: Sendable {
    let base: URL

    #if os(iOS) || ACCOUNT_TEST
        func request(_ op: String, _ arg: String = "", key: String? = nil) throws -> PeerState {
            try send(Command(op: op, arg: arg, key: key, settings: nil))
        }

        /// Words travel with every sync, including one that couldn't finish
        /// the recordings. Then record what this phone saved.
        func sync(_ vocabulary: Vocabulary) throws -> PeerState {
            let sent = vocabulary.sending
            let result = Result { try send(Command(op: "sync", arg: "", key: nil, settings: sent)) }
            if let sent, let held = try? (try? result.get()) ?? request("local") {
                vocabulary.receive(held.settings ?? [:], sent: sent)
                _ = try? send(Command(op: "note", arg: "", key: nil, settings: vocabulary.sending))
            }
            return try result.get()
        }

        private struct Command: Encodable {
            let op, arg: String
            let key: String?
            let settings: [String: Word]?
        }
    #else
        // The desktop shares its own settings through Rust.
        func request(_ op: String, _ arg: String = "", key: String? = nil) throws -> PeerState {
            try send(Command(op: op, arg: arg, key: key))
        }

        private struct Command: Encodable {
            let op, arg: String
            let key: String?
        }
    #endif

    // The Rust call performs blocking I/O. Run off the main actor and copy the
    // snapshot before returning its buffer through the matching allocator.
    private func send(_ command: Command) throws -> PeerState {
        #if os(iOS)
            // Keep the account's files (including requested WAVs) out of device
            // backups. Their key never leaves this phone, so a restored copy
            // couldn't be opened, and would block joining again.
            var folder = base.appending(path: "Account", directoryHint: .isDirectory)
            if let current = try? folder.resourceValues(forKeys: [.isSymbolicLinkKey, .isExcludedFromBackupKey]) {
                guard current.isSymbolicLink == false else { throw PeerError.unavailable }
                if current.isExcludedFromBackup != true {
                    var flags = URLResourceValues()
                    flags.isExcludedFromBackup = true
                    try folder.setResourceValues(flags)
                }
            }
        #endif
        let request = String(decoding: try JSONEncoder().encode(command), as: UTF8.self)
        #if os(macOS) && !ACCOUNT_TEST
            guard let post = MacHooks.current.withLock({ $0?.post }) else { throw PeerError.unavailable }
        #else
            let post: VaultPost = mobilePost
        #endif
        let result = cantrip_peer(base.path, request, post)
        defer { cantrip_peer_free(result) }
        let data = Data(bytes: result, count: strlen(result))
        let decoder = JSONDecoder()
        if let failure = try? decoder.decode(PeerError.self, from: data) { throw failure }
        return try decoder.decode(PeerState.self, from: data)
    }

    #if ACCOUNT_TEST
        func savedKey(_ name: String) throws -> String { throw PeerError.unavailable }
    #else
        func savedKey(_ name: String) throws -> String {
            #if os(iOS)
                if let provider = Provider(rawValue: name), let key = try? provider.key(localOnly: true) {
                    return key
                }
            #else
                if let saved = MacHooks.current.withLock({ $0?.saved }) {
                    var bytes = Data(count: 4096)
                    defer { bytes.resetBytes(in: 0..<bytes.count) }
                    let count = bytes.withUnsafeMutableBytes {
                        saved(name == "Gemini" ? 1 : 2, $0.baseAddress!, $0.count)
                    }
                    if count > 0, let key = String(data: bytes.prefix(count), encoding: .utf8) { return key }
                }
            #endif
            throw PeerError(error: "Save a \(name) key on this device before sharing it.")
        }
    #endif
}

public typealias VaultPost = @convention(c) @Sendable (
    UnsafePointer<CChar>, UnsafeRawPointer, Int, UnsafeMutableRawPointer, Int
) -> Int

#if os(iOS) || ACCOUNT_TEST
    private final class NoRedirect: NSObject, URLSessionTaskDelegate {
        func urlSession(
            _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
            newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void
        ) {
            completionHandler(nil)
        }
    }

    // One callback writes, then signals; the caller reads only after waiting.
    // URLSession never borrows Rust's pointers or runs on the waiting thread.
    private final class TransferResult: @unchecked Sendable {
        static let session: URLSession = {
            let config = URLSessionConfiguration.ephemeral
            config.urlCache = nil
            config.httpCookieStorage = nil
            config.urlCredentialStorage = nil
            config.timeoutIntervalForResource = 45
            return URLSession(configuration: config, delegate: NoRedirect(), delegateQueue: nil)
        }()
        let ready = DispatchSemaphore(value: 0)
        var status = 0
        var data: Data?
    }

    private func mobilePost(
        _ token: UnsafePointer<CChar>, _ input: UnsafeRawPointer, _ size: Int,
        _ output: UnsafeMutableRawPointer, _ capacity: Int
    ) -> Int {
        guard size > 0, size <= 900_000 else { return 0 }
        #if ACCOUNT_TEST
            guard let port = ProcessInfo.processInfo.environment["CANTRIP_TEST_PORT"],
                let number = UInt16(port), number > 0 else { return 0 }
            let endpoint = URL(string: "http://127.0.0.1:\(number)/v2")!
        #else
            let endpoint = URL(string: "https://cantrip-sync.mistystep.io/v2")!
        #endif
        var request = URLRequest(url: endpoint)
        request.httpMethod = "POST"
        request.httpBody = Data(bytes: input, count: size)
        request.setValue("Bearer " + String(cString: token), forHTTPHeaderField: "Authorization")
        request.setValue("application/json", forHTTPHeaderField: "Content-Type")
        let result = TransferResult()
        TransferResult.session.dataTask(with: request) { data, response, error in
            defer { result.ready.signal() }
            guard error == nil, let response = response as? HTTPURLResponse else { return }
            result.status = response.statusCode
            result.data = data
        }.resume()
        result.ready.wait()
        // A refused device forgets its keys. Only the service answers in JSON,
        // so a page from a network in between is an outage.
        if result.status == 403, (try? JSONSerialization.jsonObject(with: result.data ?? Data())) == nil { return 0 }
        guard result.status == 200 else { return -result.status }
        guard let data = result.data, data.count <= capacity else { return 0 }
        data.copyBytes(to: output.assumingMemoryBound(to: UInt8.self), count: data.count)
        return data.count
    }
#endif
