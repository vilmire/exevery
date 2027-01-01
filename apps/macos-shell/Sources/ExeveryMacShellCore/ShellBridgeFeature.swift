import Foundation

/// A part of the app that is built outside this package. An app that adds
/// features gives them to `ShellHTTPBridge.features` before anything is asked of
/// the bridge, which knows them only by this protocol. Every requirement has a
/// default that does nothing.
public protocol ShellBridgeFeature: AnyObject {
    /// Answers a request no route of the bridge itself takes; nil when it is
    /// not this feature's either. The token was checked already.
    func response(to request: ShellHTTPRequest, on bridge: ShellHTTPBridge) -> ShellHTTPResponse?
    /// Refuses an action on a program that is not one of the Windows launchers.
    func refusal(action: String, target: String, on bridge: ShellHTTPBridge) -> ShellHTTPResponse?
    /// What a failed exevery-core command meant, when its message is this feature's.
    func coreFailure(stderr: String, step: ShellCoreStep) -> ShellCoreFailure?
    /// The Steam app id of an environment this feature made.
    func steamAppID(instanceID: String) -> String?
    /// Arguments of `container config-set` for what a settings change says of this feature.
    func configArguments(from object: [String: Any]) -> [String]
    /// This feature's part of an environment's settings, from core's record of them.
    func config(from raw: [String: Any]) -> [String: Any]
    /// Environment for every exevery-core process.
    var coreEnvironment: [String: String] { get }
    func beforeProgramChange(instance: String, on bridge: ShellHTTPBridge) -> ShellHTTPResponse?
    func recipeApplication(at path: String, text: String) -> String?
    func beforeRecipeExport(_ text: String, on bridge: ShellHTTPBridge) -> ShellHTTPResponse?
    func programSettings(instance: String, registration: String, request: String, on bridge: ShellHTTPBridge) -> ShellHTTPResponse?
    func beforeProgramOpen(instance: String, registration: String?, on bridge: ShellHTTPBridge) -> ShellHTTPResponse?
    /// Only for a real launch. The completion belongs to that exact request.
    func prepareProgramLaunch(instance: String, registration: String?, review: Any?, on bridge: ShellHTTPBridge) -> ShellProgramLaunch?
    func programOpened(instance: String, registration: String?, on bridge: ShellHTTPBridge)
    /// The app is up.
    func willUninstall(instance:String, on bridge: ShellHTTPBridge)
    func appStarted(on bridge: ShellHTTPBridge)
}

extension ShellBridgeFeature {
    public func response(to request: ShellHTTPRequest, on bridge: ShellHTTPBridge) -> ShellHTTPResponse? { nil }
    public func refusal(action: String, target: String, on bridge: ShellHTTPBridge) -> ShellHTTPResponse? { nil }
    public func coreFailure(stderr: String, step: ShellCoreStep) -> ShellCoreFailure? { nil }
    public func steamAppID(instanceID: String) -> String? { nil }
    public func configArguments(from object: [String: Any]) -> [String] { [] }
    public func config(from raw: [String: Any]) -> [String: Any] { [:] }
    public var coreEnvironment: [String: String] { [:] }
    public func beforeProgramChange(instance: String, on bridge: ShellHTTPBridge) -> ShellHTTPResponse? { nil }
    public func recipeApplication(at path: String, text: String) -> String? { nil }
    public func beforeRecipeExport(_ text: String, on bridge: ShellHTTPBridge) -> ShellHTTPResponse? { nil }
    public func programSettings(instance: String, registration: String, request: String, on bridge: ShellHTTPBridge) -> ShellHTTPResponse? { nil }
    public func beforeProgramOpen(instance: String, registration: String?, on bridge: ShellHTTPBridge) -> ShellHTTPResponse? { nil }
    public func prepareProgramLaunch(instance: String, registration: String?, review: Any?, on bridge: ShellHTTPBridge) -> ShellProgramLaunch? { nil }
    public func programOpened(instance: String, registration: String?, on bridge: ShellHTTPBridge) {}
    public func willUninstall(instance:String, on bridge: ShellHTTPBridge) {}
    public func appStarted(on bridge: ShellHTTPBridge) {}
}

/// Where a exevery-core command failed: an ordinary one, or a step of adding a program.
public enum ShellCoreStep: Sendable { case command, setup }

public struct ShellCoreFailure {
    public var statusCode: Int
    public var code: String
    public var message: String
    /// Used instead of `message` for an app whose details stay private.
    public var privateMessage: String
    public var details: [String: Any]

    public init(statusCode: Int, code: String, message: String, privateMessage: String, details: [String: Any]) {
        self.statusCode = statusCode
        self.code = code
        self.message = message
        self.privateMessage = privateMessage
        self.details = details
    }
}

extension ShellHTTPBridge {
    func featureRefusal(action: String, target: String) -> ShellHTTPResponse? {
        for feature in features {
            if let refusal = feature.refusal(action: action, target: target, on: self) { return refusal }
        }
        return nil
    }

    func featureFailure(stderr: String, step: ShellCoreStep) -> ShellCoreFailure? {
        for feature in features {
            if let failure = feature.coreFailure(stderr: stderr, step: step) { return failure }
        }
        return nil
    }

    public func resolveCurrentAppVersion() -> String {
        if let envVer = ProcessInfo.processInfo.environment["EXEVERY_APP_VERSION"]?.trimmingCharacters(in: .whitespacesAndNewlines),
           !envVer.isEmpty {
            return envVer
        }
        if let bundleVer = (Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
           !bundleVer.isEmpty {
            return bundleVer
        }
        return "0.1.0"
    }
}

/// Per-request choices. Never write these to a registration or display policy.
public struct ShellProgramLaunch {
    public let cancelled: Bool
    public let display: String?
    public let gameMode: Bool?
    private let complete: (Bool) -> Void

    public init(cancelled: Bool = false, display: String? = nil, gameMode: Bool? = nil,
                complete: @escaping (Bool) -> Void = { _ in }) {
        self.cancelled = cancelled
        self.display = display
        self.gameMode = gameMode
        self.complete = complete
    }

    public func callAsFunction(_ accepted: Bool) { complete(accepted) }
}
