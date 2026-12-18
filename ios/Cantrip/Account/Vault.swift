import CryptoKit
import Foundation
import Security
#if os(macOS)
    import CoreImage.CIFilterBuiltins
#endif

enum LinkFailure: LocalizedError {
    case unavailable, denied, full, corrupt, keychain, invite, key, unpaired, large, pairing
    var errorDescription: String? {
        switch self {
        case .unavailable: "Sync paused. Check your connection and try again."
        case .denied: "Access ended or the code expired. Pair again from your Mac."
        case .full: "The 1 GB account is full. Your originals are still on this device."
        case .corrupt: "Couldn’t verify this copy. Your originals are safe."
        case .keychain: "Unlock this device and allow Cantrip to use Keychain."
        case .invite: "This Mac needs a private beta invitation."
        case .key: "Save this key in API keys on your Mac first."
        case .unpaired: "Pair an iPhone first."
        case .large: "One note is too large for the beta. Other notes can still sync."
        case .pairing: "Use the current code from Cantrip on your Mac."
        }
    }
}

extension Data {
    var hexString: String { map { String(format: "%02x", $0) }.joined() }
}

struct Seal: Sendable {
    let id: String
    let secret: Data
    static func digest(_ value: String) -> String { Data(SHA256.hash(data: Data(value.utf8))).hexString }
    static func random() -> Data { SymmetricKey(size: .bits256).withUnsafeBytes { Data($0) } }
    static func valid(_ id: String) -> Bool {
        id.utf8.count == 64 && id.utf8.allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
    }
    func key(_ domain: String) -> SymmetricKey {
        HKDF<SHA256>.deriveKey(
            inputKeyMaterial: SymmetricKey(data: secret), salt: Data(id.utf8),
            info: Data("cantrip/v1/\(domain)".utf8), outputByteCount: 32)
    }
    func tag(_ bytes: Data) -> String {
        Data(HMAC<SHA256>.authenticationCode(for: bytes, using: key("names"))).hexString
    }
    func encrypt(_ bytes: Data, _ purpose: String) throws -> Data {
        guard
            let combined = try AES.GCM.seal(
                bytes, using: key("content"),
                authenticating: Data("\(id)/\(purpose)".utf8)
            ).combined
        else { throw LinkFailure.corrupt }
        return combined
    }
    func decrypt(_ data: Data?, _ purpose: String) throws -> Data {
        guard let data,
            let bytes = try? AES.GCM.open(
                AES.GCM.SealedBox(combined: data),
                using: key("content"), authenticating: Data("\(id)/\(purpose)".utf8))
        else { throw LinkFailure.corrupt }
        return bytes
    }
}

struct Scan: Sendable {
    let id: String
    let seed: Data
    init(id: String) {
        self.id = id
        seed = Seal.random()
    }
    #if os(macOS)
        func qrImage() -> CGImage? {
            let filter = CIFilter.qrCodeGenerator()
            filter.message = Data(code.utf8)
            filter.correctionLevel = "M"
            guard let image = filter.outputImage else { return nil }
            return CIContext().createCGImage(image, from: image.extent)
        }
    #endif

    static func candidate(in values: [String]) -> String? {
        values.first { (try? Scan(code: $0)) != nil }
    }

    init(code: String) throws {
        let parts = code.components(separatedBy: ".")
        guard parts.count == 3, parts[0] == "CANTRIP1", Seal.valid(parts[1]),
            let data = Data(base64Encoded: parts[2]), data.count == 32
        else { throw LinkFailure.pairing }
        id = parts[1]
        seed = data
    }
    var code: String { "CANTRIP1.\(id).\(seed.base64EncodedString())" }
    var seal: Seal { Seal(id: id, secret: seed) }
    var challenge: String { seal.key("claim").withUnsafeBytes { Data($0).hexString } }
    func fingerprint(_ device: String) -> String {
        let tag = seal.tag(Data(device.utf8)).prefix(8).uppercased()
        return "\(tag.prefix(4)) \(tag.suffix(4))"
    }
}

struct Login: Codable, Sendable {
    let id: String
    let token: String
    let root: Data
    let owner: Bool
    var seal: Seal { Seal(id: id, secret: root) }
    var device: String { Seal.digest(token) }
    init(id: String, token: String = Seal.random().hexString, root: Data = Seal.random(), owner: Bool = true) {
        self.id = id
        self.token = token
        self.root = root
        self.owner = owner
    }
    func send(
        _ op: String, hash: String? = nil, name: String? = nil, value: Data? = nil,
        version: String? = nil, cursor: String? = nil
    ) async throws -> Reply {
        try await Wire.call(
            Request(
                id: id, op: op, tokenHash: hash, name: name, value: value,
                version: version, cursor: cursor), token: token)
    }
}

struct Request: Codable, Sendable {
    let id, op: String
    var tokenHash, name: String?
    var value: Data?
    var version, cursor: String?
    var amount: Int?
}
struct Reply: Decodable, Sendable {
    struct Entry: Decodable, Sendable { let name, version: String }
    var credentials: [String: Data]?
    var used: Int?
    var paired, pending: Bool?
    var waiting, peer: String?
    var value, envelope: Data?
    var records: [Entry]?
}

#if os(iOS) || ACCOUNT_TEST
    private final class NoRedirect: NSObject, URLSessionTaskDelegate {
        func urlSession(
            _ session: URLSession, task: URLSessionTask, willPerformHTTPRedirection response: HTTPURLResponse,
            newRequest request: URLRequest, completionHandler: @escaping @Sendable (URLRequest?) -> Void
        ) {
            completionHandler(nil)
        }
    }
#endif

enum Wire {
    #if os(iOS) || ACCOUNT_TEST
        private static let session = URLSession(
            configuration: .ephemeral, delegate: NoRedirect(), delegateQueue: nil)
    #endif
    static func call(_ request: Request, token: String) async throws -> Reply {
        guard Seal.valid(token), Seal.valid(request.id) else { throw LinkFailure.corrupt }
        let bytes = try JSONEncoder().encode(request)
        guard bytes.count <= 900_000 else { throw LinkFailure.large }
        let data: Data
        let status: Int
        #if os(macOS) && !ACCOUNT_TEST
            guard let post = MacHooks.current.withLock({ $0?.post }) else { throw LinkFailure.unavailable }
            (data, status) = await withCheckedContinuation { continuation in
                DispatchQueue.global(qos: .utility).async {
                    var result = Data(count: 900_000)
                    let count = token.withCString { key in
                        bytes.withUnsafeBytes { src in
                            result.withUnsafeMutableBytes { dst in
                                post(key, src.baseAddress!, src.count, dst.baseAddress!, dst.count)
                            }
                        }
                    }
                    continuation.resume(returning: count > 0 ? (Data(result.prefix(count)), 200) : (Data(), -count))
                }
            }
        #else
            var endpoint = URL(string: "https://cantrip-sync.mistystep.io/v1")!
            #if ACCOUNT_TEST
                if let port = ProcessInfo.processInfo.environment["CANTRIP_TEST_PORT"] {
                    guard let number = UInt16(port), number > 0 else { throw LinkFailure.unavailable }
                    endpoint = URL(string: "http://127.0.0.1:\(number)/v1")!
                }
            #endif
            var urlRequest = URLRequest(
                url: endpoint,
                cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: 45)
            urlRequest.httpMethod = "POST"
            urlRequest.httpBody = bytes
            urlRequest.setValue("Bearer " + token, forHTTPHeaderField: "Authorization")
            urlRequest.setValue("application/json", forHTTPHeaderField: "Content-Type")
            let (payload, response) = try await session.data(for: urlRequest)
            data = payload
            status = (response as? HTTPURLResponse)?.statusCode ?? 0
        #endif
        switch status {
        case 403: throw LinkFailure.denied
        case 507: throw LinkFailure.full
        case 200 where data.count <= 900_000: return try JSONDecoder().decode(Reply.self, from: data)
        default: throw LinkFailure.unavailable
        }
    }
}

struct LocalLogin: Sendable {
    let folder: URL
    var marker: URL { folder.appending(path: "linked") }
    var enrolled: Bool { FileManager.default.fileExists(atPath: marker.path) }
    var invitation: String? {
        guard let code = try? String(contentsOf: folder.appending(path: "invite"), encoding: .utf8),
            Seal.valid(code)
        else { return nil }
        return code
    }
    private var query: [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "io.mistystep.cantrip.account.v1",
            kSecAttrAccount as String: "device",
        ]
    }
    func read() throws -> Login? {
        guard enrolled else { return nil }
        var lookup = query
        lookup[kSecReturnData as String] = true
        var result: CFTypeRef?
        guard SecItemCopyMatching(lookup as CFDictionary, &result) == errSecSuccess,
            let data = result as? Data, let login = try? JSONDecoder().decode(Login.self, from: data),
            login.root.count == 32 && Seal.valid(login.id) && Seal.valid(login.token)
        else { throw LinkFailure.keychain }
        return login
    }
    func save(_ login: Login) throws {
        try FileManager.default.createDirectory(
            at: folder, withIntermediateDirectories: true,
            attributes: [.posixPermissions: 0o700])
        var fields = [kSecValueData as String: try JSONEncoder().encode(login)] as [String: Any]
        #if os(iOS)
            fields[kSecAttrAccessible as String] = kSecAttrAccessibleWhenUnlockedThisDeviceOnly
        #endif
        var rc = SecItemUpdate(query as CFDictionary, fields as CFDictionary)
        if rc == errSecItemNotFound {
            rc = SecItemAdd(query.merging(fields) { _, v in v } as CFDictionary, nil)
        }
        guard rc == errSecSuccess else { throw LinkFailure.keychain }
        try Data().write(to: marker, options: .atomic)
    }
    func forget() throws {
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw LinkFailure.keychain }
        if enrolled { try FileManager.default.removeItem(at: marker) }
    }
}
