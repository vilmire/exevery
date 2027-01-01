import Darwin
import Foundation

public enum ShellHTTPListenerConfigError: Error, Equatable, Sendable {
    case bindHostMustBeLoopback
    case invalidPort
}

public struct ShellHTTPListenerConfig: Equatable, Sendable {
    public let bindHost: String
    public let port: UInt16

    public init(bindHost: String = "127.0.0.1", port: UInt16 = 0) throws {
        guard Self.isLoopback(bindHost) else {
            throw ShellHTTPListenerConfigError.bindHostMustBeLoopback
        }
        self.bindHost = bindHost
        self.port = port
    }

    public static func isLoopback(_ host: String) -> Bool {
        let normalized = host.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return normalized == "127.0.0.1" || normalized == "localhost" || normalized == "::1" || normalized == "[::1]"
    }
}

public enum ShellHTTPListenerError: Error, Equatable, Sendable {
    case socketCreateFailed
    case bindFailed
    case listenFailed
    case localAddressUnavailable
    case unsupportedBindHost
    case alreadyStarted
    case notStarted
}

final class LockedBoolean: @unchecked Sendable {
    private let lock = NSLock()
    private var value: Bool

    init(_ value: Bool) {
        self.value = value
    }

    func get() -> Bool {
        lock.lock()
        defer { lock.unlock() }
        return value
    }

    func set(_ value: Bool) {
        lock.lock()
        self.value = value
        lock.unlock()
    }
}

/// `@unchecked Sendable`: its owner starts and stops it; the accept loop reads what `start` set.
public final class ShellHTTPListener: @unchecked Sendable {
    private let listenerConfig: ShellHTTPListenerConfig
    private let token: BridgeToken
    private let context: ShellHTTPBridgeContext
    private let executor: ExeveryCoreExecutor
    private let fileDialogProvider: ShellFileDialogProvider?
    private let features: [any ShellBridgeFeature]
    private let queue = DispatchQueue(label: "exevery.shell-http-listener")
    private let clientQueue = DispatchQueue(label: "exevery.shell-http-listener.clients", attributes: .concurrent)
    private var socketFD: Int32 = -1
    private var isRunning = false
    private var bridge: ShellHTTPBridge?

    public private(set) var boundPort: UInt16 = 0

    public init(
        listenerConfig: ShellHTTPListenerConfig,
        token: BridgeToken,
        context: ShellHTTPBridgeContext,
        executor: ExeveryCoreExecutor,
        fileDialogProvider: ShellFileDialogProvider? = nil,
        features: [any ShellBridgeFeature] = []
    ) throws {
        guard listenerConfig.bindHost == "127.0.0.1" || listenerConfig.bindHost.lowercased() == "localhost" else {
            throw ShellHTTPListenerError.unsupportedBindHost
        }
        self.listenerConfig = listenerConfig
        self.token = token
        self.context = context
        self.executor = executor
        self.fileDialogProvider = fileDialogProvider
        self.features = features
    }

    deinit {
        stop()
    }

    public func start() throws {
        guard !isRunning else {
            throw ShellHTTPListenerError.alreadyStarted
        }

        let fd = socket(AF_INET, SOCK_STREAM, 0)
        guard fd >= 0 else {
            throw ShellHTTPListenerError.socketCreateFailed
        }

        var reuse: Int32 = 1
        setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, &reuse, socklen_t(MemoryLayout<Int32>.size))

        var address = sockaddr_in()
        address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = in_port_t(listenerConfig.port).bigEndian
        guard inet_pton(AF_INET, "127.0.0.1", &address.sin_addr) == 1 else {
            close(fd)
            throw ShellHTTPListenerError.unsupportedBindHost
        }

        let bindResult = withUnsafePointer(to: &address) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { sockaddrPointer in
                Darwin.bind(fd, sockaddrPointer, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard bindResult == 0 else {
            close(fd)
            throw ShellHTTPListenerError.bindFailed
        }

        guard listen(fd, SOMAXCONN) == 0 else {
            close(fd)
            throw ShellHTTPListenerError.listenFailed
        }

        var actualAddress = sockaddr_in()
        var actualLength = socklen_t(MemoryLayout<sockaddr_in>.size)
        let nameResult = withUnsafeMutablePointer(to: &actualAddress) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) { sockaddrPointer in
                getsockname(fd, sockaddrPointer, &actualLength)
            }
        }
        guard nameResult == 0 else {
            close(fd)
            throw ShellHTTPListenerError.localAddressUnavailable
        }

        socketFD = fd
        boundPort = UInt16(bigEndian: actualAddress.sin_port)
        let baseURL = URL(string: "http://127.0.0.1:\(boundPort)")!
        let bridgeConfig = try ShellHTTPBridgeConfig(baseURL: baseURL, token: token, context: context)
        bridge = ShellHTTPBridge(
            config: bridgeConfig,
            executor: executor,
            fileDialogProvider: fileDialogProvider
        )
        bridge?.features = features
        isRunning = true

        queue.async { [weak self] in
            self?.acceptLoop()
        }
    }

    public func stop() {
        guard socketFD >= 0 else {
            isRunning = false
            return
        }
        isRunning = false
        shutdown(socketFD, SHUT_RDWR)
        close(socketFD)
        socketFD = -1
    }

    public func openLauncherLink(_ uri: String) {
        bridge?.openLauncherLink(uri)
    }

    public func notifyOpenFiles(_ paths: [String]) {
        bridge?.enqueueAndPublishOpenFiles(paths)
    }

    /// Builds the .NET base prefix new apps start from, in the background, at
    /// startup.
    public func prefetchDotnetBase() {
        bridge?.prefetchDotnetBase()
    }

    /// Tidies up after macOS on drives without extended attributes, once the app has settled.
    public func removeCompanionFiles() {
        bridge?.removeCompanionFiles(after: 30)
    }

    /// Tells the features the app is up.
    public func startFeatures() {
        guard let bridge else { return }
        bridge.features.forEach { $0.appStarted(on: bridge) }
    }

    @discardableResult public func shutdownAllRuntimeProcesses() -> Bool {
        bridge?.shutdownAllRuntimeProcesses() ?? false
    }

    /// At quit, so the drive can be ejected once Exevery is gone.
    public func closeOpenedLibraryImages() {
        bridge?.closeOpenedLibraryImages()
    }

    private func acceptLoop() {
        while isRunning {
            let clientFD = accept(socketFD, nil, nil)
            if clientFD < 0 {
                continue
            }
            var noSigPipe: Int32 = 1
            setsockopt(clientFD, SOL_SOCKET, SO_NOSIGPIPE, &noSigPipe, socklen_t(MemoryLayout<Int32>.size))
            clientQueue.async { [weak self] in
                self?.handleClient(clientFD)
                close(clientFD)
            }
        }
    }

    private func handleClient(_ clientFD: Int32) {
        guard let bridge else {
            writeResponse(
                errorResponse(statusCode: 503, code: "bridge_unavailable", message: "Shell HTTP bridge is not ready."),
                to: clientFD
            )
            return
        }

        do {
            let request = try readRequest(from: clientFD)
            if request.method == .get && request.url.path == "/events" {
                handleEventStream(request, clientFD: clientFD, bridge: bridge)
                return
            }
            let response = try bridge.handle(request)
            writeResponse(response, to: clientFD)
        } catch {
            writeResponse(
                errorResponse(statusCode: 400, code: "malformed_http_request", message: "Malformed HTTP request."),
                to: clientFD
            )
        }
    }

    private func handleEventStream(_ request: ShellHTTPRequest, clientFD: Int32, bridge: ShellHTTPBridge) {
        guard bridge.acceptsEventStream(request) else {
            writeResponse(
                errorResponse(statusCode: 401, code: "invalid_bridge_token", message: "Missing or invalid shell bridge token."),
                to: clientFD
            )
            return
        }

        var headers = "HTTP/1.1 200 OK\r\n"
        var responseHeaders = ShellHTTPResponse.corsHeaders
        responseHeaders["content-type"] = "text/event-stream"
        responseHeaders["cache-control"] = "no-cache"
        responseHeaders["connection"] = "keep-alive"
        for (key, value) in responseHeaders {
            headers += "\(key): \(value)\r\n"
        }
        headers += "\r\n"

        guard sendString(headers, to: clientFD) else {
            return
        }

        let writeLock = NSLock()
        let disconnected = LockedBoolean(false)
        var lastStatusFingerprint = ""

        @Sendable func sendLocked(_ text: String) -> Bool {
            writeLock.lock()
            defer { writeLock.unlock() }
            if disconnected.get() {
                return false
            }
            let ok = sendString(text, to: clientFD)
            if !ok {
                disconnected.set(true)
            }
            return ok
        }

        @Sendable func sendEvent(type: String, id: UInt64? = nil, payload: [String: Any] = [:]) -> Bool {
            var eventPayload = payload
            eventPayload["type"] = type
            eventPayload["at"] = ISO8601DateFormatter().string(from: Date())
            guard let data = try? JSONSerialization.data(withJSONObject: eventPayload, options: [.sortedKeys]),
                  let json = String(data: data, encoding: .utf8)
            else {
                return true
            }
            var text = ""
            if let id {
                text += "id: \(id)\n"
            }
            text += "event: \(type)\n"
            text += "data: \(json)\n\n"
            return sendLocked(text)
        }

        let subscription = bridge.eventHub.subscribe { event in
            _ = sendEvent(type: event.type, id: event.id, payload: event.payload)
        }
        defer {
            subscription.cancel()
        }

        guard sendEvent(type: "bridge.ready", payload: ["mode": "shell-http"]) else {
            return
        }

        var tick = 0
        while isRunning && !disconnected.get() {
            // This block runs as long as the page is open, so each round frees what it read.
            let delivered = autoreleasepool {
                guard let status = bridge.currentRuntimeStatusEventObject(),
                      let fingerprintData = try? JSONSerialization.data(withJSONObject: status, options: [.sortedKeys])
                else { return true }
                let fingerprint = String(data: fingerprintData, encoding: .utf8) ?? ""
                guard fingerprint != lastStatusFingerprint else { return true }
                lastStatusFingerprint = fingerprint
                return sendEvent(type: "runtime.status", payload: status)
            }
            guard delivered else { break }

            tick += 1
            if tick % 15 == 0, !sendLocked(": keep-alive\n\n") {
                break
            }
            Thread.sleep(forTimeInterval: 1.0)
        }
    }

    private func readRequest(from clientFD: Int32) throws -> ShellHTTPRequest {
        var data = Data()
        var buffer = [UInt8](repeating: 0, count: 4096)
        var headerEndRange: Range<Data.Index>?

        while headerEndRange == nil {
            let received = Darwin.recv(clientFD, &buffer, buffer.count, 0)
            if received <= 0 {
                break
            }
            data.append(buffer, count: received)
            headerEndRange = data.range(of: Data([13, 10, 13, 10]))
            if data.count > 64 * 1024 {
                break
            }
        }

        guard let headerEndRange else {
            throw ShellHTTPListenerError.notStarted
        }

        let headerData = data[..<headerEndRange.lowerBound]
        guard let headerText = String(data: headerData, encoding: .utf8) else {
            throw ShellHTTPListenerError.notStarted
        }

        let lines = headerText.components(separatedBy: "\r\n")
        guard let requestLine = lines.first else {
            throw ShellHTTPListenerError.notStarted
        }
        let requestParts = requestLine.split(separator: " ", maxSplits: 2).map(String.init)
        guard requestParts.count >= 2, let method = ShellHTTPMethod(rawValue: requestParts[0]) else {
            throw ShellHTTPListenerError.notStarted
        }

        var headers: [String: String] = [:]
        for line in lines.dropFirst() {
            guard let separator = line.firstIndex(of: ":") else {
                continue
            }
            let key = String(line[..<separator]).trimmingCharacters(in: .whitespacesAndNewlines)
            let value = String(line[line.index(after: separator)...]).trimmingCharacters(in: .whitespacesAndNewlines)
            headers[key] = value
        }

        let bodyStart = headerEndRange.upperBound
        var body = Data(data[bodyStart...])
        let contentLength = headers.first { $0.key.lowercased() == "content-length" }.flatMap { Int($0.value) } ?? 0
        while body.count < contentLength {
            let received = Darwin.recv(clientFD, &buffer, buffer.count, 0)
            if received <= 0 {
                break
            }
            body.append(buffer, count: received)
        }
        if body.count > contentLength {
            body = body.prefix(contentLength)
        }

        let target = requestParts[1]
        guard let url = URL(string: "http://127.0.0.1:\(boundPort)\(target)") else {
            throw ShellHTTPListenerError.notStarted
        }
        return ShellHTTPRequest(method: method, url: url, headers: headers, body: body.isEmpty ? nil : body)
    }

    private func writeResponse(_ response: ShellHTTPResponse, to clientFD: Int32) {
        var headers = "HTTP/1.1 \(response.statusCode) \(reasonPhrase(for: response.statusCode))\r\n"
        var responseHeaders = response.headers
        responseHeaders["content-length"] = String(response.body.count)
        responseHeaders["connection"] = "close"
        for (key, value) in responseHeaders {
            headers += "\(key): \(value)\r\n"
        }
        headers += "\r\n"

        guard sendString(headers, to: clientFD) else { return }
        response.body.withUnsafeBytes { rawBuffer in
            if let baseAddress = rawBuffer.baseAddress, response.body.count > 0 {
                _ = sendAllBytes(baseAddress, count: response.body.count, to: clientFD)
            }
        }
    }

    private func sendAllBytes(_ baseAddress: UnsafeRawPointer, count: Int, to clientFD: Int32) -> Bool {
        var totalSent = 0
        while totalSent < count {
            let sent = Darwin.send(clientFD, baseAddress.advanced(by: totalSent), count - totalSent, 0)
            if sent > 0 {
                totalSent += sent
            } else if sent < 0 && (errno == EINTR || errno == EAGAIN) {
                continue
            } else {
                return false
            }
        }
        return true
    }

    private func sendString(_ text: String, to clientFD: Int32) -> Bool {
        let utf8 = Array(text.utf8)
        guard !utf8.isEmpty else { return true }
        return utf8.withUnsafeBytes { rawBuffer in
            guard let base = rawBuffer.baseAddress else { return false }
            return sendAllBytes(base, count: utf8.count, to: clientFD)
        }
    }

    private func reasonPhrase(for statusCode: Int) -> String {
        switch statusCode {
        case 200: "OK"
        case 204: "No Content"
        case 304: "Not Modified"
        case 400: "Bad Request"
        case 401: "Unauthorized"
        case 404: "Not Found"
        case 502: "Bad Gateway"
        case 503: "Service Unavailable"
        default: "OK"
        }
    }

    private func jsonResponse(statusCode: Int, object: [String: Any]) -> ShellHTTPResponse {
        let body = (try? JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])) ?? Data("{}".utf8)
        return ShellHTTPResponse(statusCode: statusCode, body: body)
    }

    private func errorResponse(statusCode: Int, code: String, message: String) -> ShellHTTPResponse {
        jsonResponse(statusCode: statusCode, object: ["ok": false, "error": ["code": code, "message": message]])
    }
}
