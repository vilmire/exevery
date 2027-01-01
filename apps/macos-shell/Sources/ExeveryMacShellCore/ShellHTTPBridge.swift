import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

public enum ShellHTTPMethod: String, Equatable, Sendable {
    case get = "GET"
    case post = "POST"
    case put = "PUT"
    case options = "OPTIONS"
}

public struct ShellHTTPRequest: Equatable, Sendable {
    public let method: ShellHTTPMethod
    public let url: URL
    public let headers: [String: String]
    public let body: Data?

    public init(
        method: ShellHTTPMethod,
        url: URL,
        headers: [String: String] = [:],
        body: Data? = nil
    ) {
        self.method = method
        self.url = url
        self.headers = headers
        self.body = body
    }
}

public struct ShellHTTPResponse: Equatable, Sendable {
    public static let corsHeaders = [
        "access-control-allow-origin": "*",
        // The web UI is a file:// page, so every call is cross-origin and the
        // browser preflights anything but GET and POST: a method missing here
        // fails before it reaches the bridge.
        "access-control-allow-methods": "GET, POST, PUT, OPTIONS",
        "access-control-allow-headers": "Authorization, Content-Type, X-Exevery-Bridge-Token",
        "cache-control": "no-store, no-cache, must-revalidate"
    ]

    public let statusCode: Int
    public let headers: [String: String]
    public let body: Data

    public init(statusCode: Int, headers: [String: String] = ["content-type": "application/json"], body: Data) {
        self.statusCode = statusCode
        self.headers = Self.corsHeaders.merging(headers) { _, responseValue in responseValue }
        self.body = body
    }
}

public enum ShellHTTPBridgeConfigError: Error, Equatable, Sendable {
    case baseURLMustBeLocalHTTP
    case tokenRequired
}

public struct ShellHTTPBridgeContext: Equatable, Sendable {
    public let profilesDirectory: String
    public let dataDirectory: String
    /// The `runtimes/` directory of shipped runtime manifests (repo checkout
    /// or bundle Resources); the host-metal manifest is found under it.
    public let runtimesDirectory: String
    public let runtimeCacheDirectory: String
    public let metalRunnerPath: String?
    public let metalRuntimeDirectory: String?

    public init(
        profilesDirectory: String,
        dataDirectory: String,
        runtimesDirectory: String,
        runtimeCacheDirectory: String,
        metalRunnerPath: String? = nil,
        metalRuntimeDirectory: String? = nil
    ) {
        self.profilesDirectory = profilesDirectory
        self.dataDirectory = dataDirectory
        self.runtimesDirectory = runtimesDirectory
        self.runtimeCacheDirectory = runtimeCacheDirectory
        self.metalRunnerPath = metalRunnerPath
        self.metalRuntimeDirectory = metalRuntimeDirectory
    }

    public static let fixture = ShellHTTPBridgeContext(
        profilesDirectory: "/repo/profiles",
        dataDirectory: "/tmp/exevery-data",
        runtimesDirectory: "/repo/runtimes",
        runtimeCacheDirectory: "/tmp/exevery-runtimes"
    )
}

public struct ShellHTTPBridgeConfig: Equatable, Sendable {
    public let baseURL: URL
    public let token: BridgeToken
    public let context: ShellHTTPBridgeContext

    public init(baseURL: URL, token: BridgeToken, context: ShellHTTPBridgeContext) throws {
        guard Self.isLocalHTTP(baseURL) else {
            throw ShellHTTPBridgeConfigError.baseURLMustBeLocalHTTP
        }
        guard !token.rawValue.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
            throw ShellHTTPBridgeConfigError.tokenRequired
        }
        self.baseURL = baseURL
        self.token = token
        self.context = context
    }

    public static func isLocalHTTP(_ url: URL) -> Bool {
        guard url.scheme?.lowercased() == "http", let host = url.host?.lowercased() else {
            return false
        }
        return host == "127.0.0.1" || host == "localhost" || host == "::1" || host == "[::1]"
    }
}

public enum ExeveryCoreExecutorError: Error, Equatable, Sendable {
    case processFailed(exitCode: Int32, stderr: String)
}

public protocol ExeveryCoreExecutor {
    func run(args: [String], presentStats: String) throws -> Data
    func run(args: [String]) throws -> Data
    /// Run with `stdin` written to the child's standard input. Secrets go this
    /// way, because other processes of the same user can read argv and the
    /// environment.
    func run(args: [String], stdin: Data) throws -> Data
    func run(args: [String], stderrLine: @escaping @Sendable (String) -> Void) throws -> Data
}

extension ExeveryCoreExecutor {
    public func run(args: [String], presentStats: String) throws -> Data { try run(args: args) }

    /// Executors that cannot take input ignore it.
    public func run(args: [String], stdin: Data) throws -> Data {
        try run(args: args)
    }

    public func run(args: [String], stderrLine: @escaping @Sendable (String) -> Void) throws -> Data {
        try run(args: args)
    }
}

private final class LockedData: @unchecked Sendable {
    private let lock = NSLock()
    private var data = Data()

    func append(_ chunk: Data) {
        lock.lock()
        data.append(chunk)
        lock.unlock()
    }

    func snapshot() -> Data {
        lock.lock()
        defer { lock.unlock() }
        return data
    }

    func appendLines(_ chunk: Data) -> [String] {
        lock.withLock {
            data.append(chunk)
            guard let end = data.lastIndex(of: 10) else { return [] }
            let lines = String(decoding: data[...end], as: UTF8.self).split(separator: "\n").map(String.init)
            data = Data(data[data.index(after: end)...])
            return lines
        }
    }
}

public final class ExeveryCoreProcessExecutor: ExeveryCoreExecutor, Sendable {
    /// Where exevery-core is. Exposed because a `Process.terminationHandler`
    /// is `@Sendable` and cannot capture the bridge, but can capture a path.
    public let executableURL: URL
    public let environmentOverrides: [String: String]
    public let runtimeCacheDirectory: String?

    public init(
        executableURL: URL,
        environmentOverrides: [String: String] = [:],
        runtimeCacheDirectory: String? = nil
    ) {
        self.executableURL = executableURL
        self.environmentOverrides = environmentOverrides
        self.runtimeCacheDirectory = runtimeCacheDirectory
    }

    public func run(args: [String]) throws -> Data {
        try run(args: args, stdinData: nil)
    }

    public func run(args: [String], stdin: Data) throws -> Data {
        try run(args: args, stdinData: stdin)
    }

    public func run(args: [String], stderrLine: @escaping @Sendable (String) -> Void) throws -> Data {
        try run(args: args, stdinData: nil, stderrLine: stderrLine)
    }

    public func run(args: [String], presentStats: String) throws -> Data {
        try run(args: args, stdinData: nil, presentStats: presentStats)
    }

    /// The app version the core reports as its own, in place of its crate version.
    /// Nil when the environment already names one, or outside a bundle.
    public static func appVersionForCore(environment: [String: String], bundleVersion: String?) -> String? {
        func value(_ raw: String?) -> String? {
            let text = raw?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
            return text.isEmpty ? nil : text
        }
        if value(environment["EXEVERY_APP_VERSION_OVERRIDE"]) != nil { return nil }
        return value(environment["EXEVERY_APP_VERSION"]) ?? value(bundleVersion)
    }

    private func run(args: [String], stdinData: Data?, presentStats: String? = nil, stderrLine: (@Sendable (String) -> Void)? = nil) throws -> Data {
        return try autoreleasepool {
            let process = Process()
            process.executableURL = ShellRuntimePaths.resolveExistingExecutableURL(executableURL)
            process.arguments = args
            var env = ProcessInfo.processInfo.environment
            var didModifyEnv = false
            if !environmentOverrides.isEmpty {
                for (k, v) in environmentOverrides {
                    if k == "EXEVERY_METAL_RUNNER_BIN" || k == "EXEVERY_METAL_RUNNER_PATH" {
                        env[k] = ShellRuntimePaths.resolveExistingExecutablePath(v)
                    } else {
                        env[k] = v
                    }
                }
                didModifyEnv = true
            }
            if !args.starts(with: ["container", "stop-metal"]),
               !ShellRuntimePaths.isHostMetalRuntimeReady(atPath: env["EXEVERY_METAL_RUNTIME_DIR"]),
               let cacheDir = runtimeCacheDirectory ?? env["EXEVERY_RUNTIME_CACHE_DIR"],
               !cacheDir.isEmpty,
               let resolvedMetalDir = ShellRuntimePaths.resolveMetalRuntimeDirectory(
                   configuredDirectory: env["EXEVERY_METAL_RUNTIME_DIR"],
                   runtimeCacheDirectory: cacheDir,
                   environment: env
               ),
               ShellRuntimePaths.isHostMetalRuntimeReady(atPath: resolvedMetalDir) {
                env["EXEVERY_METAL_RUNTIME_DIR"] = resolvedMetalDir
                didModifyEnv = true
            }
            if let version = Self.appVersionForCore(
                environment: env,
                bundleVersion: Bundle.main.object(forInfoDictionaryKey: "CFBundleShortVersionString") as? String
            ) {
                env["EXEVERY_APP_VERSION_OVERRIDE"] = version
                didModifyEnv = true
            }
            if args.starts(with: ["container", "launch-metal"]) {
                // The in-game overlay speaks the app's language.
                env["EXEVERY_UI_LOCALE"] = ShellShortcutLauncher.currentLocale()
                didModifyEnv = true
            }
            if let presentStats {
                env["DXMT_PRESENT_STATS"] = presentStats
                didModifyEnv = true
            }
            if didModifyEnv {
                process.environment = env
            }

            let stdout = Pipe()
            let stderr = Pipe()
            defer {
                try? stdout.fileHandleForReading.close()
                try? stdout.fileHandleForWriting.close()
                try? stderr.fileHandleForReading.close()
                try? stderr.fileHandleForWriting.close()
            }
            process.standardOutput = stdout
            process.standardError = stderr
            let stdinPipe: Pipe? = stdinData == nil ? nil : Pipe()
            if let stdinPipe {
                process.standardInput = stdinPipe
            }

            let output = LockedData()
            let errorOutput = LockedData()
            let diagnosticLines = LockedData()
            let outputGroup = DispatchGroup()

            // Each pipe is read to its end on a thread of its own. A readability handler can
            // miss the end when the core exits, and the request then waited for a timeout.
            func drain(_ pipe: Pipe, _ take: @escaping @Sendable (Data) -> Void) {
                let handle = pipe.fileHandleForReading
                outputGroup.enter()
                Thread.detachNewThread {
                    while case let chunk = handle.availableData, !chunk.isEmpty { take(chunk) }
                    outputGroup.leave()
                }
            }

            try process.run()
            try? stdout.fileHandleForWriting.close()
            try? stderr.fileHandleForWriting.close()
            drain(stdout) { output.append($0) }
            drain(stderr) { chunk in
                errorOutput.append(chunk)
                if let stderrLine { diagnosticLines.appendLines(chunk).forEach(stderrLine) }
            }
            if let stdinPipe, let stdinData {
                try? stdinPipe.fileHandleForWriting.write(contentsOf: stdinData)
                try? stdinPipe.fileHandleForWriting.close()
                try? stdinPipe.fileHandleForReading.close()
            }
            process.waitUntilExit()
            outputGroup.wait()

            if process.terminationStatus != 0 {
                throw ExeveryCoreExecutorError.processFailed(
                    exitCode: process.terminationStatus,
                    stderr: String(data: errorOutput.snapshot(), encoding: .utf8) ?? ""
                )
            }
            return output.snapshot()
        }
    }
}

public enum ShellHTTPBridgeError: Error, Equatable, Sendable {
    case requestURLMustMatchBridgeBase
}

/// What the bridge reads off this Mac before it decides something.
public struct ShellHostReadings: Sendable {
    /// Processes left in a prefix.
    public var prefixCensus: @Sendable (_ prefixPath: String) -> Result<[pid_t], PrefixResidualCensus.Failure>
    /// Whether the folder holds a runtime that can run.
    public var isRuntimeReady: @Sendable (_ runtimeDirectory: String?) -> Bool
    /// Free bytes on the volume of a path; 0 when it does not answer.
    public var freeBytes: @Sendable (_ path: String) -> UInt64

    public init(
        prefixCensus: @escaping @Sendable (String) -> Result<[pid_t], PrefixResidualCensus.Failure> = { PrefixResidualCensus.scan(prefixPath: $0) },
        isRuntimeReady: @escaping @Sendable (String?) -> Bool = { ShellRuntimePaths.isHostMetalRuntimeReady(atPath: $0) },
        freeBytes: @escaping @Sendable (String) -> UInt64 = { ShellHTTPBridge.queryVolumeSpaceBytes(at: $0).freeBytes }
    ) {
        self.prefixCensus = prefixCensus
        self.isRuntimeReady = isRuntimeReady
        self.freeBytes = freeBytes
    }
}

/// `@unchecked Sendable`: requests come on many queues, and what they change is behind the
/// locks below; the replaceable parts are set before the listener starts.
public final class ShellHTTPBridge: @unchecked Sendable {
    let installInventory = InstallInventory()
    let pendingInstallers = RecipeDownload.PendingFiles()
    public let config: ShellHTTPBridgeConfig
    let host: ShellHostReadings
    // Accessed only while prefixLibraryLock is held. An explicit reconnect
    // or a successful folder selection can retry a denied volume.
    var deniedLibraries = Set<UUID>()
    let frameLock = NSLock()
    var frameSessions: [String: ShellFrameStats] = [:]
    public let executor: ExeveryCoreExecutor
    let fileDialogProvider: ShellFileDialogProvider?
    public let eventHub: ShellHTTPEventHub
    public var displays = ShellDisplays.shared
    let pendingOpenFilesLock = NSLock()
    var pendingOpenFiles: [String] = []
    /// Held while reading or changing `inFlightCustomInstallDispatches`. An
    /// install runs on `customInstallDispatchQueue`, not in its request: WebKit
    /// drops a loopback `fetch` after about a minute.
    static let customInstallDispatchLock = NSLock()
    struct CustomInstallProgress {
        var phase = "queued"
        var runtimePhases: [String] = []
        var runtimeBytes: [String: UInt64]?
    }
    struct RuntimePreparationProgress {
        let phase: String
        let bytes: [String: UInt64]?

        init?(line: String) {
            let fields = line.split(separator: " ")
            guard fields.count >= 2, fields[0] == "EXEVERY_RUNTIME_PROGRESS",
                  ["runtime_downloading", "runtime_verifying", "runtime_checking_space", "runtime_unpacking",
                   "runtime_checking_archive", "runtime_extracting", "runtime_activating",
                   "dotnet_downloading", "dotnet_installing"].contains(String(fields[1])) else { return nil }
            phase = String(fields[1])
            if fields.count == 4, let completed = UInt64(fields[2]), let total = UInt64(fields[3]),
               total > 0, completed <= total {
                bytes = ["completed": completed, "total": total]
            } else {
                bytes = nil
            }
        }
    }
    /// Behind `customInstallDispatchLock`.
    nonisolated(unsafe) static var inFlightCustomInstallDispatches: [String: CustomInstallProgress] = [:]
    static let customInstallDispatchQueue = DispatchQueue(
        label: "exevery.shell-http.custom-install-dispatch",
        qos: .userInitiated,
        attributes: .concurrent
    )
    static let hostMetalRuntimePreparationLock = NSLock()
    /// Fonts being put into prefixes in the background. Who removes a prefix
    /// waits for it first: the work makes the folder again.
    public static let prefixFontWork = DispatchGroup()
    /// Guards the `peIcon`, `peMetadata` and warm-up values below.
    static let peIconCacheLock = NSLock()
    nonisolated(unsafe) static var peIconCache: [String: String] = [:]
    /// When an executable that could not be read (its drive is away) may be tried again.
    nonisolated(unsafe) static var peIconRetryAfter: [String: Date] = [:]
    /// The program an icon was read from, as it was then, and when that was last compared.
    nonisolated(unsafe) static var peIconSources: [String: String] = [:]
    nonisolated(unsafe) static var peIconChecked: [String: Date] = [:]
    nonisolated(unsafe) static var peMetadataCache: [String: [String: Any]] = [:]
    nonisolated(unsafe) static var loadedPersistentPECacheDirs: Set<String> = []
    nonisolated(unsafe) static var inFlightPEWarmupDirs: Set<String> = []

    @discardableResult
    public static func cloneOrCopyFile(from srcPath: String, to dstPath: String) -> Bool {
        if srcPath == dstPath {
            return FileManager.default.fileExists(atPath: dstPath)
        }
        let fm = FileManager.default
        let dstURL = URL(fileURLWithPath: dstPath)
        let parentURL = dstURL.deletingLastPathComponent()
        if !fm.fileExists(atPath: parentURL.path) {
            try? fm.createDirectory(at: parentURL, withIntermediateDirectories: true)
        }
        if fm.fileExists(atPath: dstPath) {
            try? fm.setAttributes([.posixPermissions: 0o644], ofItemAtPath: dstPath)
            try? fm.removeItem(atPath: dstPath)
        }
        if Darwin.clonefile(srcPath, dstPath, 0) == 0 {
            return true
        }
        do {
            try fm.copyItem(atPath: srcPath, toPath: dstPath)
            return true
        } catch {
            return false
        }
    }

    /// Shows a saved file selected in Finder.
    public var revealFileInFinder: (URL) -> Void = { url in
        #if canImport(AppKit)
        NSWorkspace.shared.activateFileViewerSelecting([url])
        #endif
    }

    /// Where "Create support report" saves its zip: the user's Downloads
    /// folder, or the data directory when there is none.
    public var supportBundleDirectory: () -> URL? = {
        FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask).first
    }

    /// Parts of the app built outside this package; none in the shell itself.
    public var features: [any ShellBridgeFeature] = []

    /// Opens a URL in the default browser.
    public var openExternalURL: (URL) -> Void = { url in
        #if canImport(AppKit)
        NSWorkspace.shared.open(url)
        #endif
    }

    public init(
        config: ShellHTTPBridgeConfig,
        executor: ExeveryCoreExecutor,
        eventHub: ShellHTTPEventHub = ShellHTTPEventHub(),
        fileDialogProvider: ShellFileDialogProvider? = nil,
        host: ShellHostReadings = ShellHostReadings()
    ) {
        self.config = config
        self.host = host
        self.pictures = PictureCache(
            folder: URL(fileURLWithPath: config.context.dataDirectory).appendingPathComponent("picture-cache", isDirectory: true))
        self.executor = executor
        self.fileDialogProvider = fileDialogProvider
        self.eventHub = eventHub
        if let processExecutor = executor as? ExeveryCoreProcessExecutor {
            CoreRedactor.shared.configure(executableURL: processExecutor.executableURL)
        }
    }

    /// Stops every app: a running one through its owner, one that is not
    /// running by confirming nothing is left in its prefix. Used at quit and by
    /// "Stop all". Returns whether every instance was resolved.
    @discardableResult func stopAllHostMetalInstances() -> Bool {
        var cleanupResolved = true
        Self.hostMetalSyncLock.lock()
        let activeInstances = Self.activeHostMetalInstanceIDs
        var metalInstancesToStop = activeInstances
        Self.hostMetalSyncLock.unlock()

        let instancesDirURL = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
        do {
            let onDiskInstances = try FileManager.default.contentsOfDirectory(atPath: instancesDirURL.path)
            for instanceID in onDiskInstances where !instanceID.hasPrefix(".") {
                let metadataURL = instancesDirURL.appendingPathComponent(instanceID).appendingPathComponent("instance.json")
                guard let data = try? Data(contentsOf: metadataURL),
                      let metadata = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any] else {
                    cleanupResolved = false
                    let key = SHA256.hash(data: Data(instanceID.utf8)).map { String(format: "%02x", $0) }.joined()
                    fputs("EXEVERY_SHUTDOWN_CLEANUP instance_key=\(key) stage=instance_metadata reason=read_failed monotonic=\(ProcessInfo.processInfo.systemUptime)\n", stderr)
                    continue
                }
                if instanceUsesHostMetalEngine(instanceID: instanceID, metadata: metadata, migrate: false)
                    || FileManager.default.fileExists(atPath: instancesDirURL.appendingPathComponent(instanceID).appendingPathComponent(".metal-owned-control").path) {
                    metalInstancesToStop.insert(instanceID)
                }
            }
        } catch {
            let error = error as NSError
            if !(error.domain == NSCocoaErrorDomain && error.code == NSFileReadNoSuchFileError) {
                cleanupResolved = false
                fputs("EXEVERY_SHUTDOWN_CLEANUP stage=instance_list reason=read_failed monotonic=\(ProcessInfo.processInfo.systemUptime)\n", stderr)
            }
        }

        for instanceID in metalInstancesToStop.sorted() {
            let prefixPath = resolveHostMetalPrefixPath(instanceID: instanceID)
            var stopArgs = [
                "container", "stop-metal",
                instanceID,
                "--data-dir", config.context.dataDirectory
            ]
            if let rtDir = resolveEffectiveMetalRuntimeDirectory(), !rtDir.isEmpty {
                stopArgs += ["--runtime-dir", rtDir]
            }
            stopArgs.append("--json")
            // A registered app need not have been launched. An active one still
            // needs its owner's answer; that its prefix is quiet is not enough.
            if !activeInstances.contains(instanceID) { stopArgs.append("--allow-absent-owner") }
            var owned = false, ownerAbsent = false
            var failures: [[String: Any]] = []
            var coreExit: Int32 = 0
            do {
                let data = try executor.run(args: stopArgs)
                owned = Self.ownedCleanupResolved(data)
                let object = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
                if !activeInstances.contains(instanceID), let object {
                    ownerAbsent = object["ok"] as? Bool == true && object["cleanup_resolved"] as? Bool == false
                        && object["instance_id"] as? String == instanceID
                        && object["owner_absent_instances"] as? [String] == [instanceID]
                        && object["stopped_instances"] as? [String] == []
                }
                if !owned && !ownerAbsent {
                    failures = [["stage":object == nil ? "core_response" : "owner_ack",
                        "reason":object == nil ? "invalid_response" : "clean_ack_missing"]]
                }
            } catch ExeveryCoreExecutorError.processFailed(let exit, let stderr) {
                coreExit = exit
                failures = Self.ownedStopDiagnostics(stderr)?["failures"] as? [[String: Any]]
                    ?? [["stage":"core_stop", "reason":"core_stop_failed"]]
            } catch {
                coreExit = -1
                failures = [["stage":"core_stop", "reason":"execution_failed"]]
            }
            let census = Self.prefixResidualObservation(prefixPath: prefixPath, result: host.prefixCensus(prefixPath))
            if !census.quiet { failures.append(census.failure ?? ["stage":"prefix_residual", "reason":census.reason]) }
            let resolved = (owned || ownerAbsent) && census.quiet
            let instanceKey = SHA256.hash(data: Data(instanceID.utf8)).map { String(format: "%02x", $0) }.joined()
            let diagnostic: [String: Any] = ["instance_key":instanceKey, "core_exit":coreExit,
                "owner_cleanup_resolved":owned, "owner_absent":ownerAbsent,
                "prefix_residual_zero":census.quiet, "cleanup_resolved":resolved,
                "failures":failures, "monotonic":ProcessInfo.processInfo.systemUptime]
            if let data = try? JSONSerialization.data(withJSONObject: diagnostic, options: [.sortedKeys]),
               let text = String(data: data, encoding: .utf8) {
                fputs("EXEVERY_SHUTDOWN_CLEANUP \(text)\n", stderr)
            }
            if !resolved { cleanupResolved=false }
            else { Self.hostMetalSyncLock.lock();Self.activeHostMetalInstanceIDs.remove(instanceID);Self.hostMetalSyncLock.unlock() }
        }
        return cleanupResolved
    }

    @discardableResult public func shutdownAllRuntimeProcesses() -> Bool {
        let cleanupResolved = stopAllHostMetalInstances()
        if !cleanupResolved { eventHub.publish(type:"instances.cleanup-unresolved",payload:["reason":"shutdown"]) }
        return cleanupResolved
    }

    var pendingLauncherLinkNotices: [[String: Any]] = []

    /// Every picture the page is given a name for (`PictureCache`).
    let pictures: PictureCache

    // MARK: - Launcher links

    /// Which app macOS opens launcher links with.
    public var urlHandlerRegistry: ShellURLHandlerRegistry = NSWorkspaceURLHandlerRegistry()
    /// This app as Launch Services knows it; nil for a bare development binary,
    /// which cannot be a URL handler.
    public var shellAppBundleURL: URL? = ShellShortcutLauncher.openableShellApp().map { URL(fileURLWithPath: $0) }

    // MARK: - Launcher certificates

    /// Reads and trusts launcher certificates.
    public var launcherCertificateStore: ShellLauncherCertificateStore = SystemLauncherCertificateStore()
    public var loopbackAliasStore: ShellLoopbackAliasStore = SystemLoopbackAliasStore()

    let launcherCertificateCacheLock = NSLock()
    var launcherCertificateCache: [String: (stamp: String, certificates: [Data])] = [:]

    let launcherLinkLock = NSLock()
    var launcherLinkInFlight: Set<String> = []

    let windowsRuntimesPrefetchLock = NSLock()
    var windowsRuntimesPrefetchRunning = false
    let dotnetPrefetchLock = NSLock()
    var dotnetPrefetchRunning = false

}
