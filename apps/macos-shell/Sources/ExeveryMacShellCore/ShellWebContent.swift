import Foundation
#if canImport(AppKit)
import AppKit
#endif
#if canImport(WebKit)
import WebKit
#endif

public struct ShellWebContentSource: Equatable, Sendable {
    public let indexURL: URL
    public let distDirectoryURL: URL
    public let assetsDirectoryURL: URL

    public init(indexURL: URL) {
        let normalizedIndexURL = URL(fileURLWithPath: indexURL.path, isDirectory: false).standardizedFileURL
        let distDirectoryURL = normalizedIndexURL.deletingLastPathComponent()
        self.indexURL = normalizedIndexURL
        self.distDirectoryURL = distDirectoryURL
        self.assetsDirectoryURL = distDirectoryURL.appendingPathComponent("assets", isDirectory: true)
    }

    public var readAccessRootURL: URL {
        distDirectoryURL
    }
}

public enum ShellWebContentLoadState: String, Equatable, Sendable {
    case devServerRequested = "dev_server_requested"
    case bundledFileReady = "bundled_file_ready"
    case fallbackHTMLUsed = "fallback_html_used"
    case loadRequestRejected = "load_request_rejected"
    case navigationFinished = "navigation_finished"
    case navigationFailed = "navigation_failed"
}

public enum ShellWebContentEventReason: String, Equatable, Sendable {
    case devServer = "dev_server"
    case bundledDistReady = "bundled_dist_ready"
    case bundleNotBuilt = "bundle_not_built"
    case assetsIncomplete = "assets_incomplete"
    case assetPathsNotRelative = "asset_paths_not_relative"
    case invalidLoadRequest = "invalid_load_request"
    case webKitNavigationFinished = "webkit_navigation_finished"
    case webKitNavigationFailed = "webkit_navigation_failed"
}

public enum ShellWebNavigationFailureCategory: String, Equatable, Sendable {
    case cancelled
    case fileAccess = "file_access"
    case network
    case policy
    case timeout
    case unknown
}

public enum ShellWebNavigationFailureClassifier {
    public static func category(for error: Error) -> ShellWebNavigationFailureCategory {
        let nsError = error as NSError
        return category(domain: nsError.domain, code: nsError.code)
    }

    public static func category(domain: String, code: Int) -> ShellWebNavigationFailureCategory {
        switch domain {
        case NSURLErrorDomain:
            return urlErrorCategory(code: code)
        case "WebKitErrorDomain":
            return webKitErrorCategory(code: code)
        default:
            return .unknown
        }
    }

    private static func urlErrorCategory(code: Int) -> ShellWebNavigationFailureCategory {
        switch code {
        case NSURLErrorCancelled:
            return .cancelled
        case NSURLErrorTimedOut:
            return .timeout
        case NSURLErrorFileDoesNotExist, NSURLErrorFileIsDirectory, NSURLErrorNoPermissionsToReadFile:
            return .fileAccess
        case NSURLErrorCannotFindHost,
             NSURLErrorCannotConnectToHost,
             NSURLErrorNetworkConnectionLost,
             NSURLErrorDNSLookupFailed,
             NSURLErrorNotConnectedToInternet,
             NSURLErrorInternationalRoamingOff,
             NSURLErrorCallIsActive,
             NSURLErrorDataNotAllowed:
            return .network
        case NSURLErrorUserAuthenticationRequired,
             NSURLErrorUserCancelledAuthentication,
             NSURLErrorAppTransportSecurityRequiresSecureConnection:
            return .policy
        default:
            return .unknown
        }
    }

    private static func webKitErrorCategory(code: Int) -> ShellWebNavigationFailureCategory {
        switch code {
        case 102:
            return .policy
        default:
            return .unknown
        }
    }
}

public struct ShellWebContentEvent: Equatable, Sendable {
    public static let marker = "EXEVERY_SHELL_WEB_CONTENT"

    public let state: ShellWebContentLoadState
    public let reason: ShellWebContentEventReason
    public let distDirectoryExists: Bool?
    public let indexExists: Bool?
    public let assetsDirectoryExists: Bool?
    public let indexUsesRelativeAssetBase: Bool?
    public let assetReferenceCount: Int
    public let missingAssetCount: Int
    public let fallbackHTMLUsed: Bool
    public let navigationFailureCategory: ShellWebNavigationFailureCategory?

    public init(
        state: ShellWebContentLoadState,
        reason: ShellWebContentEventReason,
        distDirectoryExists: Bool? = nil,
        indexExists: Bool? = nil,
        assetsDirectoryExists: Bool? = nil,
        indexUsesRelativeAssetBase: Bool? = nil,
        assetReferenceCount: Int = 0,
        missingAssetCount: Int = 0,
        fallbackHTMLUsed: Bool = false,
        navigationFailureCategory: ShellWebNavigationFailureCategory? = nil
    ) {
        self.state = state
        self.reason = reason
        self.distDirectoryExists = distDirectoryExists
        self.indexExists = indexExists
        self.assetsDirectoryExists = assetsDirectoryExists
        self.indexUsesRelativeAssetBase = indexUsesRelativeAssetBase
        self.assetReferenceCount = assetReferenceCount
        self.missingAssetCount = missingAssetCount
        self.fallbackHTMLUsed = fallbackHTMLUsed
        self.navigationFailureCategory = navigationFailureCategory
    }

    public static func bundledReadiness(_ diagnostics: ShellWebLoadDiagnostics) -> ShellWebContentEvent {
        ShellWebContentEvent(
            state: diagnostics.isReadyForBundledFileLoad ? .bundledFileReady : .fallbackHTMLUsed,
            reason: diagnostics.eventReason,
            distDirectoryExists: diagnostics.distDirectoryExists,
            indexExists: diagnostics.indexExists,
            assetsDirectoryExists: diagnostics.assetsDirectoryExists,
            indexUsesRelativeAssetBase: diagnostics.indexUsesRelativeAssetBase,
            assetReferenceCount: diagnostics.assetReferences.count,
            missingAssetCount: diagnostics.missingAssetReferences.count,
            fallbackHTMLUsed: !diagnostics.isReadyForBundledFileLoad
        )
    }

    public static func navigationFailure(_ error: Error) -> ShellWebContentEvent {
        ShellWebContentEvent(
            state: .navigationFailed,
            reason: .webKitNavigationFailed,
            navigationFailureCategory: ShellWebNavigationFailureClassifier.category(for: error)
        )
    }

    public var safeLogMessage: String {
        var fields = [
            Self.marker,
            "state=\(state.rawValue)",
            "reason=\(reason.rawValue)",
            "asset_refs=\(assetReferenceCount)",
            "missing_assets=\(missingAssetCount)",
            "fallback=\(fallbackHTMLUsed)"
        ]
        if let distDirectoryExists {
            fields.append("dist=\(distDirectoryExists)")
        }
        if let indexExists {
            fields.append("index=\(indexExists)")
        }
        if let assetsDirectoryExists {
            fields.append("assets=\(assetsDirectoryExists)")
        }
        if let indexUsesRelativeAssetBase {
            fields.append("relative_assets=\(indexUsesRelativeAssetBase)")
        }
        if let navigationFailureCategory {
            fields.append("nav_failure=\(navigationFailureCategory.rawValue)")
        }
        return fields.joined(separator: " ")
    }
}

public protocol ShellWebContentLogger: AnyObject {
    func record(_ event: ShellWebContentEvent)
}

public final class NSLogShellWebContentLogger: ShellWebContentLogger {
    public init() {}

    public func record(_ event: ShellWebContentEvent) {
        NSLog("%@", event.safeLogMessage)
    }
}

public struct ShellWebLoadDiagnostics: Equatable, Sendable {
    public let distDirectoryExists: Bool
    public let indexExists: Bool
    public let assetsDirectoryExists: Bool
    public let assetReferences: [String]
    public let indexUsesRelativeAssetBase: Bool
    public let missingAssetReferences: [String]

    public init(
        distDirectoryExists: Bool,
        indexExists: Bool,
        assetsDirectoryExists: Bool,
        assetReferences: [String],
        indexUsesRelativeAssetBase: Bool,
        missingAssetReferences: [String]
    ) {
        self.distDirectoryExists = distDirectoryExists
        self.indexExists = indexExists
        self.assetsDirectoryExists = assetsDirectoryExists
        self.assetReferences = assetReferences
        self.indexUsesRelativeAssetBase = indexUsesRelativeAssetBase
        self.missingAssetReferences = missingAssetReferences
    }

    public var isReadyForBundledFileLoad: Bool {
        distDirectoryExists && indexExists && assetsDirectoryExists && indexUsesRelativeAssetBase && missingAssetReferences.isEmpty
    }

    public var safeUserFacingReason: String {
        if !distDirectoryExists || !indexExists {
            return "bundled web UI is not built"
        }
        if !assetsDirectoryExists || !missingAssetReferences.isEmpty {
            return "bundled web UI assets are incomplete"
        }
        if !indexUsesRelativeAssetBase {
            return "bundled web UI asset paths are not relative"
        }
        return "bundled web UI is ready"
    }

    public var eventReason: ShellWebContentEventReason {
        if !distDirectoryExists || !indexExists {
            return .bundleNotBuilt
        }
        if !assetsDirectoryExists || !missingAssetReferences.isEmpty {
            return .assetsIncomplete
        }
        if !indexUsesRelativeAssetBase {
            return .assetPathsNotRelative
        }
        return .bundledDistReady
    }
}

public enum ShellWebContentLocator {
    public static func bundledDistSource(packageDirectory: URL) -> ShellWebContentSource {
        ShellWebContentSource(indexURL: bundledDistIndexURL(packageDirectory: packageDirectory))
    }

    public static func bundledDistIndexURL(packageDirectory: URL) -> URL {
        let standardized = packageDirectory.standardizedFileURL
        // In a checkout, web-ui is the macos-shell package's sibling; in a bundle,
        // web-ui/dist is directly under Contents/Resources.
        let webUIRoot = ShellRuntimePaths.isBundleResourcesDirectory(standardized)
            ? standardized
            : standardized.deletingLastPathComponent()
        let nestedDistIndex = webUIRoot
            .appendingPathComponent("web-ui", isDirectory: true)
            .appendingPathComponent("dist", isDirectory: true)
            .appendingPathComponent("index.html", isDirectory: false)
        if FileManager.default.fileExists(atPath: nestedDistIndex.path) {
            return nestedDistIndex
        }
        let flatWebUIIndex = webUIRoot
            .appendingPathComponent("web-ui", isDirectory: true)
            .appendingPathComponent("index.html", isDirectory: false)
        if FileManager.default.fileExists(atPath: flatWebUIIndex.path) {
            return flatWebUIIndex
        }
        return nestedDistIndex
    }

    public static func diagnostics(
        for source: ShellWebContentSource,
        fileManager: FileManager = .default
    ) -> ShellWebLoadDiagnostics {
        var distIsDirectory: ObjCBool = false
        let distDirectoryExists = fileManager.fileExists(atPath: source.distDirectoryURL.path, isDirectory: &distIsDirectory) && distIsDirectory.boolValue

        var indexIsDirectory: ObjCBool = false
        let indexExists = fileManager.fileExists(atPath: source.indexURL.path, isDirectory: &indexIsDirectory) && !indexIsDirectory.boolValue

        var assetsIsDirectory: ObjCBool = false
        let assetsDirectoryExists = fileManager.fileExists(atPath: source.assetsDirectoryURL.path, isDirectory: &assetsIsDirectory) && assetsIsDirectory.boolValue

        let html = indexExists ? (try? String(contentsOf: source.indexURL, encoding: .utf8)) : nil
        let assetReferences = html.map(Self.assetReferences(in:)) ?? []
        let indexUsesRelativeAssetBase = assetReferences.allSatisfy(Self.isRelativeBundledAssetReference(_:))
        let missingAssetReferences = assetReferences.filter { reference in
            guard isRelativeBundledAssetReference(reference) else {
                return false
            }
            let normalizedReference = reference.hasPrefix("./") ? String(reference.dropFirst(2)) : reference
            let assetURL = source.distDirectoryURL.appendingPathComponent(normalizedReference, isDirectory: false)
            return !fileManager.fileExists(atPath: assetURL.path)
        }

        return ShellWebLoadDiagnostics(
            distDirectoryExists: distDirectoryExists,
            indexExists: indexExists,
            assetsDirectoryExists: assetsDirectoryExists,
            assetReferences: assetReferences,
            indexUsesRelativeAssetBase: indexUsesRelativeAssetBase,
            missingAssetReferences: missingAssetReferences
        )
    }

    private static func assetReferences(in html: String) -> [String] {
        let pattern = #"(?:src|href)\s*=\s*[\"']([^\"']+)[\"']"#
        guard let regex = try? NSRegularExpression(pattern: pattern, options: [.caseInsensitive]) else {
            return []
        }
        let range = NSRange(html.startIndex..<html.endIndex, in: html)
        return regex.matches(in: html, options: [], range: range).compactMap { match in
            guard match.numberOfRanges > 1, let referenceRange = Range(match.range(at: 1), in: html) else {
                return nil
            }
            let reference = String(html[referenceRange])
            guard reference.hasSuffix(".js") || reference.hasSuffix(".css") else {
                return nil
            }
            return reference
        }
    }

    private static func isRelativeBundledAssetReference(_ reference: String) -> Bool {
        reference.hasPrefix("./assets/") || reference.hasPrefix("assets/")
    }
}

#if canImport(AppKit)
@MainActor
public enum ShellWebViewLayout {
    @discardableResult
    public static func installFillingSubview(_ child: NSView, in container: NSView) -> [NSLayoutConstraint] {
        child.translatesAutoresizingMaskIntoConstraints = false
        if child.superview !== container {
            container.addSubview(child)
        }
        let constraints = [
            child.leadingAnchor.constraint(equalTo: container.leadingAnchor),
            child.trailingAnchor.constraint(equalTo: container.trailingAnchor),
            child.topAnchor.constraint(equalTo: container.topAnchor),
            child.bottomAnchor.constraint(equalTo: container.bottomAnchor)
        ]
        NSLayoutConstraint.activate(constraints)
        return constraints
    }
}
#endif

#if canImport(WebKit)
@MainActor
public enum ShellWebViewConfigurationPolicy {
    public static let allowFileAccessFromFileURLsKey = "allowFileAccessFromFileURLs"

    public static func applyBundledFileLoadPreferences(
        to configuration: WKWebViewConfiguration,
        for target: WebUILoadTarget
    ) {
        guard case .bundledFile = target else {
            return
        }
        configuration.preferences.setValue(true, forKey: allowFileAccessFromFileURLsKey)
    }
}
#endif
