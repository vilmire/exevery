import Foundation

public enum WebUIBridgeLaunchMode: String, Equatable, Sendable {
    case mock
    case shellHTTP = "shell-http"
}

public enum WebUIBridgeLaunchConfigError: Error, Equatable, Sendable {
    case shellHTTPBaseURLMustBeLocalHTTP
    case shellHTTPTokenRequired
    case invalidLoadURL
}

public struct WebUIBridgeLaunchConfig: Equatable, Sendable {
    public let mode: WebUIBridgeLaunchMode
    public let shellHTTPBaseURL: URL?
    public let token: BridgeToken?

    public init(
        mode: WebUIBridgeLaunchMode = .mock,
        shellHTTPBaseURL: URL? = nil,
        token: BridgeToken? = nil
    ) throws {
        if mode == .shellHTTP {
            guard let shellHTTPBaseURL, ShellHTTPBridgeConfig.isLocalHTTP(shellHTTPBaseURL) else {
                throw WebUIBridgeLaunchConfigError.shellHTTPBaseURLMustBeLocalHTTP
            }
            guard let token, !token.rawValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
                throw WebUIBridgeLaunchConfigError.shellHTTPTokenRequired
            }
        }

        self.mode = mode
        self.shellHTTPBaseURL = shellHTTPBaseURL
        self.token = token
    }

    public static func shellHTTP(
        baseURL: URL,
        token: BridgeToken
    ) throws -> WebUIBridgeLaunchConfig {
        try WebUIBridgeLaunchConfig(
            mode: .shellHTTP,
            shellHTTPBaseURL: baseURL,
            token: token
        )
    }

    public var queryItems: [URLQueryItem] {
        switch mode {
        case .mock:
            return [URLQueryItem(name: "exevery_bridge", value: "mock")]
        case .shellHTTP:
            return [
                URLQueryItem(name: "exevery_bridge", value: mode.rawValue),
                URLQueryItem(name: "exevery_bridge_url", value: shellHTTPBaseURL?.absoluteString),
                URLQueryItem(name: "exevery_bridge_token", value: token?.rawValue)
            ]
        }
    }
}

public struct WebUILoadRequest: Equatable, Sendable {
    public let url: URL
    public let readAccessURL: URL?
    public let diagnostics: ShellWebLoadDiagnostics?

    public init(
        url: URL,
        readAccessURL: URL? = nil,
        diagnostics: ShellWebLoadDiagnostics? = nil
    ) {
        self.url = url
        self.readAccessURL = readAccessURL
        self.diagnostics = diagnostics
    }
}

public extension WebUILoadTarget {
    func request(bridgeLaunchConfig: WebUIBridgeLaunchConfig? = nil) throws -> WebUILoadRequest {
        switch self {
        case .devServer(let url):
            return WebUILoadRequest(
                url: try Self.appendingBridgeQuery(to: url, bridgeLaunchConfig: bridgeLaunchConfig)
            )
        case .bundledFile(let url):
            let source = ShellWebContentSource(indexURL: url)
            return WebUILoadRequest(
                url: try Self.appendingBridgeQuery(to: url, bridgeLaunchConfig: bridgeLaunchConfig),
                readAccessURL: source.readAccessRootURL,
                diagnostics: ShellWebContentLocator.diagnostics(for: source)
            )
        }
    }

    static func appendingBridgeQuery(
        to url: URL,
        bridgeLaunchConfig: WebUIBridgeLaunchConfig?
    ) throws -> URL {
        guard let bridgeLaunchConfig else {
            return url
        }

        guard var components = URLComponents(url: url, resolvingAgainstBaseURL: false) else {
            throw WebUIBridgeLaunchConfigError.invalidLoadURL
        }

        let bridgeQueryItemNames = Set(bridgeLaunchConfig.queryItems.map(\.name))
        let existingItems = components.queryItems ?? []
        components.queryItems = existingItems.filter { !bridgeQueryItemNames.contains($0.name) } + bridgeLaunchConfig.queryItems

        guard let resolved = components.url else {
            throw WebUIBridgeLaunchConfigError.invalidLoadURL
        }
        return resolved
    }
}

public struct ShellHTTPBridgeLaunchPlan: Equatable, Sendable {
    public let listenerConfig: ShellHTTPListenerConfig
    public let token: BridgeToken
    public let context: ShellHTTPBridgeContext

    public init(
        listenerConfig: ShellHTTPListenerConfig,
        token: BridgeToken = .generate(),
        context: ShellHTTPBridgeContext
    ) {
        self.listenerConfig = listenerConfig
        self.token = token
        self.context = context
    }

    public func webUIBridgeLaunchConfig(boundPort: UInt16) throws -> WebUIBridgeLaunchConfig {
        try WebUIBridgeLaunchConfig.shellHTTP(
            baseURL: URL(string: "http://127.0.0.1:\(boundPort)")!,
            token: token
        )
    }
}

/// The page's address carries the bridge token in its query, and the log is a file.
/// Both functions keep the token out of what is written there.
public enum ShellWebLog {
    /// Scheme, host, port and path of an address: never its query or fragment.
    public static func address(_ url: URL?) -> String {
        guard let url, var parts = URLComponents(url: url, resolvingAgainstBaseURL: true) else { return "none" }
        parts.user = nil
        parts.password = nil
        parts.query = nil
        parts.fragment = nil
        return parts.string ?? "none"
    }

    /// `text` with the bridge token taken out, for what the page itself writes.
    public static func text(_ text: String, without token: BridgeToken?) -> String {
        guard let token, !token.rawValue.isEmpty else { return text }
        return text.replacingOccurrences(of: token.rawValue, with: "<token>", options: .caseInsensitive)
    }
}
