import Foundation
import Network
import Security

/// The self-signed certificate a game launcher's own local HTTPS server presents,
/// so a Mac browser can finish that launcher's browser sign-in.
///
/// Some launchers finish a browser sign-in (Google, Apple) by having the page POST
/// the result to a server the launcher runs on loopback. On Windows the launcher
/// puts its certificate in the system store; here it is in a Wine prefix, where the
/// Mac's browser does not look, and the sign-in would never return.
///
/// Trusting it is the user's choice, made from a button, and macOS asks for their
/// password. The trust holds only for SSL to the template's host name.
///
/// A template names the host the sign-in page posts to and the loopback port. The
/// certificate is read from the Windows Root store of the launcher's prefix, or else
/// from the running server.
public enum ShellLauncherCertificates {
    public struct Template: Equatable, Sendable {
        /// Stable id the web UI sends back.
        public let id: String
        public let launcher: String
        /// The name the sign-in page connects to (it must resolve to loopback).
        public let hostname: String
        /// The loopback port the launcher's server listens on.
        public let port: UInt16
    }

    public static let templates: [Template] = LauncherSettings.all.compactMap { entry in
        guard let target = entry.certificate else { return nil }
        return Template(id:entry.id, launcher:entry.name, hostname:target.hostname, port:target.port)
    }

    public static func template(id: String) -> Template? {
        templates.first { $0.id == id }
    }

    /// DER certificates in a prefix's Windows Root store (machine and user),
    /// read from Wine's registry files. Each `Root\Certificates\<hash>` key
    /// holds a serialized certificate whose property 0x20 is the DER.
    public static func windowsRootCertificates(prefixPath: String) -> [Data] {
        ["system.reg", "user.reg"].flatMap { name -> [Data] in
            let file = URL(fileURLWithPath: prefixPath).appendingPathComponent(name)
            guard let data = try? Data(contentsOf: file) else { return [] }
            return rootCertificates(inRegistryText: String(decoding: data, as: UTF8.self))
        }
    }

    static let rootKeyMarker = "SystemCertificates\\\\Root\\\\Certificates\\\\"

    public static func rootCertificates(inRegistryText text: String) -> [Data] {
        var result: [Data] = []
        for section in text.components(separatedBy: "\n[").dropFirst() {
            guard let close = section.firstIndex(of: "]"), section[..<close].contains(rootKeyMarker),
                  let blob = section.range(of: "\n\"Blob\"=hex:") else { continue }
            var hex = ""
            for line in section[blob.upperBound...].split(separator: "\n", omittingEmptySubsequences: false) {
                hex += line.filter(\.isHexDigit)
                if !line.hasSuffix("\\") { break }
            }
            if let der = certificateProperty(fromSerialized: hexBytes(hex)) { result.append(der) }
        }
        return result
    }

    private static func hexBytes(_ hex: String) -> [UInt8] {
        var bytes: [UInt8] = []
        bytes.reserveCapacity(hex.count / 2)
        var index = hex.startIndex
        while let next = hex.index(index, offsetBy: 2, limitedBy: hex.endIndex), next != index {
            if let byte = UInt8(hex[index..<next], radix: 16) { bytes.append(byte) }
            index = next
        }
        return bytes
    }

    /// Windows' serialized certificate: (property id, 1, length, value)
    /// records, little-endian; the certificate itself is property 0x20.
    private static func certificateProperty(fromSerialized bytes: [UInt8]) -> Data? {
        func u32(_ at: Int) -> Int {
            Int(bytes[at]) | Int(bytes[at + 1]) << 8 | Int(bytes[at + 2]) << 16 | Int(bytes[at + 3]) << 24
        }
        var offset = 0
        while offset + 12 <= bytes.count {
            let id = u32(offset), length = u32(offset + 8)
            offset += 12
            guard length >= 0, offset + length <= bytes.count else { return nil }
            if id == 0x20 { return Data(bytes[offset..<offset + length]) }
            offset += length
        }
        return nil
    }

    public enum Status: String, Sendable {
        /// The browser will accept the launcher's server.
        case trusted
        /// The launcher's server answers with a certificate nothing trusts.
        case untrusted
        /// No certificate for the host name, in any prefix or on the port:
        /// the launcher is not installed (or has not made one yet).
        case notFound = "not_found"
    }
}

/// Reads and trusts launcher certificates.
public protocol ShellLauncherCertificateStore: AnyObject, Sendable {
    /// The DER certificate the server on `127.0.0.1:port` presents for
    /// `hostname`, or nil when nothing answers.
    func presentedCertificate(hostname: String, port: UInt16) -> Data?
    /// Whether `der` names `hostname` among its DNS names.
    func certificate(_ der: Data, covers hostname: String) -> Bool
    /// Whether macOS accepts `der` for an SSL connection to `hostname`.
    func isTrusted(_ der: Data, hostname: String) -> Bool
    /// Trusts `der` for SSL to `hostname` in the login keychain. macOS asks
    /// the user to confirm; false when they decline or it fails.
    func trust(_ der: Data, hostname: String) -> Bool
}

public final class SystemLauncherCertificateStore: ShellLauncherCertificateStore {
    public init() {}

    public func presentedCertificate(hostname: String, port: UInt16) -> Data? {
        guard let nwPort = NWEndpoint.Port(rawValue: port) else { return nil }
        let tls = NWProtocolTLS.Options()
        let captured = CapturedCertificate()
        sec_protocol_options_set_tls_server_name(tls.securityProtocolOptions, hostname)
        // Read the certificate and refuse the connection: nothing is sent.
        sec_protocol_options_set_verify_block(tls.securityProtocolOptions, { _, trust, complete in
            let secTrust = sec_trust_copy_ref(trust).takeRetainedValue()
            if let chain = SecTrustCopyCertificateChain(secTrust) as? [SecCertificate], let leaf = chain.first {
                captured.set(SecCertificateCopyData(leaf) as Data)
            }
            complete(false)
        }, DispatchQueue.global(qos: .userInitiated))
        // Connect to loopback directly so the answer never depends on DNS.
        let connection = NWConnection(host: "127.0.0.1", port: nwPort, using: NWParameters(tls: tls))
        let done = DispatchSemaphore(value: 0)
        connection.stateUpdateHandler = { state in
            switch state {
            case .failed, .cancelled, .ready: done.signal()
            case .waiting: done.signal() // connection refused: nothing listens
            default: break
            }
        }
        connection.start(queue: DispatchQueue.global(qos: .userInitiated))
        _ = done.wait(timeout: .now() + 3)
        connection.cancel()
        return captured.get()
    }

    public func certificate(_ der: Data, covers hostname: String) -> Bool {
        guard let cert = SecCertificateCreateWithData(nil, der as CFData),
              let values = SecCertificateCopyValues(cert, [kSecOIDSubjectAltName] as CFArray, nil) as? [CFString: Any],
              let san = values[kSecOIDSubjectAltName] as? [CFString: Any],
              let entries = san[kSecPropertyKeyValue] as? [[CFString: Any]]
        else { return false }
        let wanted = hostname.lowercased()
        return entries.contains { entry in
            (entry[kSecPropertyKeyValue] as? String)?.lowercased() == wanted
        }
    }

    public func isTrusted(_ der: Data, hostname: String) -> Bool {
        guard let cert = SecCertificateCreateWithData(nil, der as CFData) else { return false }
        var trust: SecTrust?
        guard SecTrustCreateWithCertificates(cert, SecPolicyCreateSSL(true, hostname as CFString), &trust) == errSecSuccess,
              let trust else { return false }
        return SecTrustEvaluateWithError(trust, nil)
    }

    public func trust(_ der: Data, hostname: String) -> Bool {
        let file = FileManager.default.temporaryDirectory.appendingPathComponent("exevery-launcher-cert-\(UUID().uuidString).cer")
        defer { try? FileManager.default.removeItem(at: file) }
        guard (try? der.write(to: file)) != nil else { return false }
        let keychain = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Keychains/login.keychain-db").path
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/security")
        // Self-signed, so trustRoot; -p/-s pin the trust to SSL for this name.
        process.arguments = ["add-trusted-cert", "-r", "trustRoot", "-p", "ssl", "-s", hostname, "-k", keychain, file.path]
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        guard (try? process.run()) != nil else { return false }
        // macOS shows a password prompt; give the user time to answer it.
        let deadline = Date().addingTimeInterval(180)
        while process.isRunning && Date() < deadline { Thread.sleep(forTimeInterval: 0.1) }
        if process.isRunning { process.terminate(); return false }
        return process.terminationStatus == 0 && isTrusted(der, hostname: hostname)
    }
}

private final class CapturedCertificate: @unchecked Sendable {
    private let lock = NSLock()
    private var der: Data?
    func set(_ value: Data) { lock.lock(); der = value; lock.unlock() }
    func get() -> Data? { lock.lock(); defer { lock.unlock() }; return der }
}
