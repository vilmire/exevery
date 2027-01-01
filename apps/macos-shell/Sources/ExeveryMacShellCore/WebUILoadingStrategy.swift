import Foundation

public enum WebUILoadTarget: Equatable, Sendable {
    case devServer(URL)
    case bundledFile(URL)
}

public enum WebUILoadingStrategyError: Error, Equatable, Sendable {
    case invalidDevServerURL
    case devServerURLUnsupportedScheme
    case devServerURLNotLocal
}

public enum WebUILoadingStrategy {
    public static let devServerEnvironmentKey = "EXEVERY_WEB_UI_DEV_SERVER"

    public static func resolve(
        environment: [String: String] = ProcessInfo.processInfo.environment,
        packageDirectory: URL
    ) throws -> WebUILoadTarget {
        if let rawDevServerURL = environment[devServerEnvironmentKey]?.trimmingCharacters(in: .whitespacesAndNewlines),
           !rawDevServerURL.isEmpty {
            guard let url = URL(string: rawDevServerURL), url.scheme != nil, url.host != nil else {
                throw WebUILoadingStrategyError.invalidDevServerURL
            }
            guard ["http", "https"].contains(url.scheme?.lowercased() ?? "") else {
                throw WebUILoadingStrategyError.devServerURLUnsupportedScheme
            }
            guard isLocalDevServer(url) else {
                throw WebUILoadingStrategyError.devServerURLNotLocal
            }
            return .devServer(url)
        }

        return .bundledFile(webUIDistIndexURL(packageDirectory: packageDirectory))
    }

    public static func webUIDistIndexURL(packageDirectory: URL) -> URL {
        ShellWebContentLocator.bundledDistIndexURL(packageDirectory: packageDirectory)
    }

    private static func isLocalDevServer(_ url: URL) -> Bool {
        guard let host = url.host?.lowercased() else {
            return false
        }
        return host == "127.0.0.1" || host == "localhost" || host == "::1" || host == "[::1]"
    }
}
