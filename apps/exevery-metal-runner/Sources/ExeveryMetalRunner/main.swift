import Foundation
import ExeveryMetalRunnerCore

let args = Array(CommandLine.arguments.dropFirst())
let env = ProcessInfo.processInfo.environment

// Checked before any entry point: this runner has one engine, ARM64 + FEX.
if let refusal = MetalRunnerPlanner.hostEngineRefusal(env) {
    fputs("EXEVERY_HOST_ENGINE_UNSUPPORTED \(refusal)\n", stderr)
    exit(2)
}
if MetalRunnerPlanner.missingSelectedModuleHost(env) {
    fputs("EXEVERY_RUNTIME_COMPONENT_MISSING The selected runtime lacks the configured Linux module host.\n", stderr)
    exit(2)
}

/// A hidden window says nothing about a running installer. Only a real
/// process exit or the current owner's explicit Finish ends this wait.
func waitForProgramsTheInstallerLeftOpen(prefix: String, userFinished: () -> Bool) {
    var announced = false
    while MetalRunnerPlanner.prefixHasForegroundPrograms(prefixPath: prefix) {
        if userFinished() {
            fputs("EXEVERY_INSTALL stage=user_confirmed_completion\n", stderr)
            return
        }
        if !announced {
            fputs("EXEVERY_INSTALL stage=installer_programs_open\n", stderr)
            announced = true
        }
        Thread.sleep(forTimeInterval: 1)
    }
    if announced { fputs("EXEVERY_INSTALL stage=installer_programs_closed\n", stderr) }
}

/// Boots the environment, then runs what installs the program: a script or a command.
func runOwnedInstall(executable: String, arguments: [String]) -> Int32 {
    let owner = OwnedScriptLaunch()
    guard let prefix = env["EXEVERY_PREFIX_DIR"] else { return 2 }
    let control: InstanceControl
    do {
        control = try InstanceControl(environment: env, prefixPath: prefix,
            stop: { owner.stop() }, resolved: { OwnedScriptLaunch.prefixIsQuiet(prefix) && !MetalRunnerPlanner.hasUnownedCleanupResiduals }, cancelExitCode: 130, diagnostics: { owner.diagnostic })
    } catch {
        fputs("EXEVERY_INSTALL stage=owner_control reason=control_setup_failed\n", stderr)
        return 2
    }
    let handlers = owner.installStopHandlers { clean in control.complete(clean: clean && OwnedScriptLaunch.prefixIsQuiet(prefix)) }
    defer { handlers.forEach { $0.cancel() } }
    var launchEnvironment = env
    for key in ["EXEVERY_OWNED_CONTROL_DIR", "EXEVERY_OWNED_CONTROL_TOKEN", "EXEVERY_OWNED_INSTANCE_PATH"] {
        launchEnvironment.removeValue(forKey: key)
    }
    launchEnvironment["WINEPREFIX"] = prefix
    let plan = MetalRunnerPlanner.buildLaunchPlan(cliArgs: ["cmd.exe"], baseEnvironment: launchEnvironment)
    var environment = WineAddonPolicy.installerEnvironment(plan.environment)
    environment["WINEPREFIX"] = prefix
    environment["EXEVERY_WINE_BIN"] = plan.wineExecutablePath
    environment["EXEVERY_WINE_CMD"] = plan.wineExecutablePath
    let serverPath = URL(fileURLWithPath: plan.wineExecutablePath).deletingLastPathComponent().appendingPathComponent("wineserver").path
    environment["EXEVERY_WINESERVER_CMD"] = serverPath
    func finish(_ code: Int32) -> Int32 {
        let clean = owner.stop() && OwnedScriptLaunch.prefixIsQuiet(prefix) && !MetalRunnerPlanner.hasUnownedCleanupResiduals
        control.complete(clean: clean)
        return clean ? code : 2
    }
    do {
        guard !MetalRunnerPlanner.rejectIncompatiblePrefix(plan: plan) else {
            fputs("EXEVERY_INSTALL stage=bootstrap reason=needs_runtime_arch required=win64_wow64 existing_prefix_preserved=1\n", stderr)
            return finish(2)
        }
        // The settings written into the prefix so far are not hives Wine saved. A server
        // that sees a system.reg without `#arch=` makes a win32 prefix, so stash them
        // before the owned server reads any registry, as an ordinary launch does.
        MetalRunnerPlanner.ensureDosdevicesDriveLinks(plan: plan)
        var hiveSeedsWaiting = try MetalRunnerPlanner.stashUnbootedHives(plan: plan)
        let reuseSeededPrefix = MetalRunnerPlanner.canReuseSeededInstallPrefix(plan: plan)
        // A cloned .NET prefix already has Wine-saved hives. Merge its
        // settings before the first server reads them.
        if reuseSeededPrefix && hiveSeedsWaiting {
            guard OwnedScriptLaunch.prefixIsQuiet(prefix),
                  MetalRunnerPlanner.mergeStashedHiveSeeds(plan: plan) else {
                fputs("EXEVERY_INSTALL stage=bootstrap reason=seed_merge_unresolved\n", stderr)
                return finish(2)
            }
            hiveSeedsWaiting = false
        }
        let registrations = hiveSeedsWaiting ? nil : PrefixRegistrations.begin(plan: plan)
        guard registrations != nil || !PrefixRegistrations.needsRecovery(prefix: prefix) else { return finish(2) }
        do { try owner.startServer(executable: serverPath, prefix: prefix, environment: environment) }
        catch { registrations?.finish(succeeded: false, cancelled: true); throw error }
        try WineAddonPolicy.validateDeclaredDependencies(environment: environment, executable: environment["EXEVERY_INSTALLER_PATH"])
        if reuseSeededPrefix {
            fputs("EXEVERY_INSTALL stage=bootstrap action=reuse_seeded_prefix\n", stderr)
        } else if hiveSeedsWaiting || !FileManager.default.fileExists(atPath: prefix + "/system.reg") ||
                    !FileManager.default.fileExists(atPath: prefix + "/drive_c/windows/system32/kernel32.dll") {
            fputs("EXEVERY_INSTALL stage=bootstrap action=wineboot_noninteractive\n", stderr)
            try owner.spawn(executable: plan.wineExecutablePath, arguments: WineAddonPolicy.bootstrapArguments(prefix: prefix),
                environment: WineAddonPolicy.bootstrapEnvironment(environment))
            while true {
                if let status = try owner.poll() {
                    guard status == 0 else { return finish(status) }
                    try owner.completeStage()
                    PrefixRegistrations.markCurrent(plan: plan)
                    fputs("EXEVERY_INSTALL stage=bootstrap result=completed\n", stderr)
                    break
                }
                Thread.sleep(forTimeInterval: 0.01)
            }
        }
        if hiveSeedsWaiting {
            guard owner.stopServerForRestart() else {
                fputs("EXEVERY_INSTALL stage=bootstrap reason=server_restart_stop_unresolved\n", stderr)
                return finish(2)
            }
            guard MetalRunnerPlanner.mergeStashedHiveSeeds(plan: plan) else {
                fputs("EXEVERY_INSTALL stage=bootstrap reason=seed_merge_unresolved\n", stderr)
                return finish(2)
            }
            try owner.startServer(executable: serverPath, prefix: prefix, environment: environment)
        }
        if let registrations {
            fputs("EXEVERY_INSTALL stage=bootstrap action=update_registrations\n", stderr)
            try owner.spawn(executable: plan.wineExecutablePath, arguments: PrefixRegistrations.arguments,
                environment: registrations.environment)
            let status: Int32
            while true {
                if let result = try owner.poll() {
                    status = result
                    break
                }
                Thread.sleep(forTimeInterval: 0.05)
            }
            try owner.completeStage()
            guard owner.stopServerForRestart() else {
                fputs("EXEVERY_INSTALL stage=bootstrap reason=server_restart_stop_unresolved\n", stderr)
                return finish(2)
            }
            registrations.finish(succeeded: status == 0)
            guard !PrefixRegistrations.needsRecovery(prefix: prefix) else { return finish(2) }
            try owner.startServer(executable: serverPath, prefix: prefix, environment: environment)
            registrations.serverDidRestart()
        }
        // No time limit: the first of these is the installation's first Wine command and
        // waits out the prefix boot, however long that takes. Cancel reaches it through
        // owner.poll(). None of them is fatal.
        func prepare(_ arguments: [String], _ failure: String) throws -> Bool {
            try owner.spawn(executable: plan.wineExecutablePath, arguments: arguments, environment: environment)
            while true {
                if let status = try owner.poll() {
                    try owner.completeStage()
                    if status != 0 { fputs("EXEVERY_INSTALL stage=bootstrap reason=\(failure)\n", stderr) }
                    return status == 0
                }
                Thread.sleep(forTimeInterval: 0.01)
            }
        }
        if let args = WineAddonPolicy.managedInstallerRegistryArguments(environment: environment) {
            _ = try prepare(args, "managed_registry_update_failed")
        }
        // An installer's own pages (its licence terms) need it before the installer
        // starts; without it they only stay empty.
        if let args = WineAddonPolicy.mshtmlRegistrationArguments(environment: environment) {
            _ = try prepare(args, "mshtml_register_failed")
        }
        // The settings a launch puts into the registry, which an installer meets too.
        var refused: Error?
        MetalRunnerPlanner.applyHostMetalRegistryIfNeeded(plan: plan) { arguments in
            do { return try prepare(arguments, "settings_import_failed") } catch { refused = error; return false }
        }
        if let refused { throw refused }
        try owner.spawn(executable: executable, arguments: arguments, environment: environment)
        while true {
            if let status = try owner.poll() {
                // Only an installer that exited successfully can offer to finish. The
                // request shortens the wait for windows left open; finish() still
                // checks that the prefix is quiet.
                if status == 0 { control.allowInstallerFinish() }
                waitForProgramsTheInstallerLeftOpen(prefix: prefix) { status == 0 && control.installerFinishRequested() }
                return finish(status)
            }
            Thread.sleep(forTimeInterval: 0.01)
        }
    } catch {
        if let missing = error as? WineAddonPolicy.MissingDependency { fputs("EXEVERY_INSTALL \(missing)\n", stderr) }
        fputs("EXEVERY_INSTALL stage=producer reason=spawn_or_wait_failed\n", stderr)
        return finish(2)
    }
}

if args.first == "--owned-install-script", args.count == 2 {
    exit(runOwnedInstall(executable: "/bin/sh", arguments: [args[1]]))
}
if args.first == "--owned-install-command", args.count >= 2 {
    exit(runOwnedInstall(executable: args[1], arguments: Array(args.dropFirst(2))))
}

/// Hands something to a Wine session that is already running, through `start`: a URI
/// (such as a launcher's `battlenet://…` sign-in return) to the prefix's registered
/// handler, or a program and its arguments (`start /d`), as opening a second program
/// does on Windows. Never starts a server, which nobody would own: a prefix without a
/// running one is refused (exit 3), and the caller launches the app first.
func runForward(marker: String, startArguments: [String]) -> Int32 {
    var forwardEnvironment = env
    for key in ["EXEVERY_OWNED_CONTROL_DIR", "EXEVERY_OWNED_CONTROL_TOKEN", "EXEVERY_OWNED_INSTANCE_PATH"] {
        forwardEnvironment.removeValue(forKey: key)
    }
    let plan = MetalRunnerPlanner.buildLaunchPlan(cliArgs: startArguments, baseEnvironment: forwardEnvironment)
    guard let prefix = plan.environment["WINEPREFIX"], !prefix.isEmpty,
          FileManager.default.isExecutableFile(atPath: plan.wineExecutablePath) else {
        fputs("\(marker) reason=no_runtime\n", stderr)
        return 2
    }
    // The session of an update ends before the app's own begins.
    let updateDeadline = Date().addingTimeInterval(PrefixRegistrations.timeout + 30)
    while PrefixRegistrations.isUpdating(prefix: prefix), Date() < updateDeadline { Thread.sleep(forTimeInterval: 0.2) }
    guard !PrefixRegistrations.isUpdating(prefix: prefix), OwnedScriptLaunch.prefixServerIsRunning(prefix) else {
        fputs("\(marker) reason=not_running\n", stderr)
        return 3
    }
    let servicesDeadline = Date().addingTimeInterval(30)
    while !MetalRunnerPlanner.windowsServicesRun(prefixPath: prefix) {
        guard Date() < servicesDeadline, OwnedScriptLaunch.prefixServerIsRunning(prefix) else {
            fputs("\(marker) reason=not_running\n", stderr)
            return 3
        }
        Thread.sleep(forTimeInterval: 0.2)
    }
    let process = Process()
    process.executableURL = URL(fileURLWithPath: plan.wineExecutablePath)
    process.arguments = startArguments
    process.environment = plan.environment
    // The handler may be the launcher itself, starting for good; it must not
    // hold the caller's pipes open (core waits for them to close).
    process.standardInput = FileHandle.nullDevice
    process.standardOutput = FileHandle.nullDevice
    process.standardError = FileHandle.nullDevice
    do { try process.run() } catch {
        fputs("\(marker) reason=spawn_failed\n", stderr)
        return 2
    }
    // `start` returns once the handler has the URI; it is not the app.
    let deadline = Date().addingTimeInterval(30)
    while process.isRunning && Date() < deadline { Thread.sleep(forTimeInterval: 0.05) }
    if process.isRunning {
        process.terminate()
        fputs("\(marker) reason=start_timeout\n", stderr)
        return 2
    }
    print("\(marker)_OK status=\(process.terminationStatus)")
    return process.terminationStatus == 0 ? 0 : 2
}

/// Runs the runtime's window helper (`lib/exevery/aarch64-windows/exevery-wm.exe`)
/// in the app's running session and passes its stdout through: the app's
/// windows and tray icons as JSON, or the result of acting on one. Like a
/// forward it never starts a session: 3 when none runs, 4 when the runtime has
/// no helper, otherwise the helper's own status (2: no such window or icon).
func runWindowHelper(helperArguments: [String]) -> Int32 {
    var helperEnvironment = env
    for key in ["EXEVERY_OWNED_CONTROL_DIR", "EXEVERY_OWNED_CONTROL_TOKEN", "EXEVERY_OWNED_INSTANCE_PATH"] {
        helperEnvironment.removeValue(forKey: key)
    }
    let plan = MetalRunnerPlanner.buildLaunchPlan(cliArgs: ["exevery-wm.exe"], baseEnvironment: helperEnvironment)
    guard let prefix = plan.environment["WINEPREFIX"], !prefix.isEmpty,
          FileManager.default.isExecutableFile(atPath: plan.wineExecutablePath) else {
        fputs("EXEVERY_WINDOW_HELPER reason=no_runtime\n", stderr)
        return 2
    }
    guard !PrefixRegistrations.isUpdating(prefix: prefix),
          OwnedScriptLaunch.prefixServerIsRunning(prefix), MetalRunnerPlanner.windowsServicesRun(prefixPath: prefix) else {
        fputs("EXEVERY_WINDOW_HELPER reason=not_running\n", stderr)
        return 3
    }
    let wineRoot = URL(fileURLWithPath: plan.wineExecutablePath).deletingLastPathComponent().deletingLastPathComponent()
    let helper: String
    if let operation = helperArguments.first, ["tasks", "end-task", "stop-service"].contains(operation) {
        guard let executable = Bundle.main.executableURL else { return 4 }
        helper = executable.deletingLastPathComponent().appendingPathComponent("exevery-tasks.exe").path
    } else {
        helper = wineRoot.appendingPathComponent("lib/exevery/aarch64-windows/exevery-wm.exe").path
    }
    guard FileManager.default.fileExists(atPath: helper) else {
        fputs("EXEVERY_WINDOW_HELPER reason=no_helper\n", stderr)
        return 4
    }
    var environment = plan.environment
    environment["WINEDEBUG"] = "-all"
    let process = Process()
    let output = Pipe()
    process.executableURL = URL(fileURLWithPath: plan.wineExecutablePath)
    process.arguments = [helper] + helperArguments
    process.environment = environment
    process.standardInput = FileHandle.nullDevice
    process.standardOutput = output
    process.standardError = FileHandle.nullDevice
    do { try process.run() } catch {
        fputs("EXEVERY_WINDOW_HELPER reason=spawn_failed\n", stderr)
        return 2
    }
    // Read while it runs: a large list must not block on a full pipe.
    var data = Data()
    let reader = Thread { data = output.fileHandleForReading.readDataToEndOfFile() }
    reader.start()
    // exevery-core holds a shared session lock while this helper runs, and a stop
    // needs the exclusive one within six seconds.
    let deadline = Date().addingTimeInterval(4)
    while process.isRunning && Date() < deadline { Thread.sleep(forTimeInterval: 0.02) }
    if process.isRunning {
        process.terminate()
        fputs("EXEVERY_WINDOW_HELPER reason=timeout\n", stderr)
        return 2
    }
    while !reader.isFinished { Thread.sleep(forTimeInterval: 0.01) }
    FileHandle.standardOutput.write(data)
    return process.terminationStatus
}

if args.first == "--window-helper", args.count >= 2 {
    exit(runWindowHelper(helperArguments: Array(args.dropFirst())))
}

if args.first == "--forward-uri", args.count == 2 {
    exit(runForward(marker: "EXEVERY_FORWARD_URI", startArguments: ["start", args[1]]))
}

if args.first == "--forward-exec", args.count >= 2 {
    exit(runForward(marker: "EXEVERY_FORWARD_EXEC", startArguments: MetalRunnerPlanner.forwardProgramArguments(Array(args.dropFirst()))))
}

if args.first == "--print-plan-json" {
    let remaining = Array(args.dropFirst())
    let plan = MetalRunnerPlanner.buildLaunchPlan(cliArgs: remaining, baseEnvironment: env)
    let payload: [String: Any] = [
        "ok": true,
        "wine_executable": plan.wineExecutablePath,
        "arguments": plan.arguments,
        "graphics_backend": plan.graphicsBackend,
        "game_mode_enabled": plan.gameModeEnabled
    ]
    let data = try JSONSerialization.data(withJSONObject: payload, options: [.sortedKeys])
    FileHandle.standardOutput.write(data)
    FileHandle.standardOutput.write(Data("\n".utf8))
    exit(0)
}

func runOwnedLaunch() -> Int32 {
var launchEnvironment=env
for key in ["EXEVERY_OWNED_CONTROL_DIR","EXEVERY_OWNED_CONTROL_TOKEN","EXEVERY_OWNED_INSTANCE_PATH"] { launchEnvironment.removeValue(forKey:key) }
let builtPlan = MetalRunnerPlanner.buildLaunchPlan(cliArgs: args, baseEnvironment: launchEnvironment)
do { try WineAddonPolicy.validateDeclaredDependencies(environment: builtPlan.environment, executable: builtPlan.arguments.first) }
catch { fputs("EXEVERY_LAUNCH \(error)\n", stderr); return 2 }
_ = setsid()

if env["EXEVERY_ALLOW_STUB_RUNTIME"] != "1" {
    if builtPlan.wineExecutablePath.isEmpty || !FileManager.default.isExecutableFile(atPath: builtPlan.wineExecutablePath) {
        let desc = builtPlan.wineExecutablePath.isEmpty ? "<unresolved>" : builtPlan.wineExecutablePath
        fputs("exevery-metal-runner: Wine executable not found or not executable (\(desc)). Ensure host-metal-v1 runtime is prepared.\n", stderr)
        return 1
    }
    // Before the ready marker and anything that writes to the prefix (drive links write
    // system.reg, the hive stash moves it, the server and wineboot rewrite it). Core refuses
    // the same prefixes before it spawns the runner; this covers a runner started directly.
    if MetalRunnerPlanner.rejectIncompatiblePrefix(plan: builtPlan) {
        return 1
    }
}

print("EXEVERY_METAL_RUNTIME_READY renderer=\(builtPlan.graphicsBackend) gamemode=\(builtPlan.gameModeEnabled ? 1 : 0)")
fflush(stdout)

if env["EXEVERY_ALLOW_STUB_RUNTIME"] == "1" {
    print("EXEVERY_WINE_READY stub=1 target=\(builtPlan.arguments.joined(separator: " "))")
    return 0
}

if MetalRunnerPlanner.focusRunningProgram(plan: builtPlan) {
    print("EXEVERY_WINE_READY focused_existing=1")
    fflush(stdout)
    return 0
}
/// How long a stop waits for unowned Wine processes in the prefix to exit on
/// their own after the wineserver is gone. exevery-core waits longer than this
/// for the stop result (`metal_instance_control::OWNER_ACK_WAIT`).
let lateExitGrace: TimeInterval = 10
let ownership = OwnedLaunch()
var control: InstanceControl?
if env["EXEVERY_OWNED_CONTROL_DIR"] != nil {
    do {
        guard let prefix=builtPlan.environment["WINEPREFIX"] else { return 2 }
        control=try InstanceControl(environment:env,prefixPath:prefix,owner:ownership,resolved:{ MetalRunnerPlanner.unownedCleanupSettled(within: lateExitGrace) })
    } catch { fputs("EXEVERY_INSTANCE_CONTROL_UNRESOLVED \(error)\n",stderr);return 2 }
}
let stopHandlers = ownership.installStopHandlers(additionalResolved: {
    let clear = MetalRunnerPlanner.unownedCleanupSettled(within: lateExitGrace)
    control?.complete(clean:clear)
    return clear
})
defer { stopHandlers.forEach { $0.cancel() } }
func finish(_ code: Int32) -> Int32 {
    let stopped = ownership.stop()
    let clean=stopped && MetalRunnerPlanner.unownedCleanupSettled(within: lateExitGrace)
    control?.complete(clean:clean)
    return clean ? code : 2
}
// Only once the control record says `ready`: exevery-core waits for that answer, and folding a
// large cache on an external drive is slow. A stop is answered while this runs.
MetalRunnerPlanner.consolidateDxmtPipelineCache(plan: builtPlan)
let hiveSeedsWaiting: Bool
var registrations: PrefixRegistrations?
do {
    guard let prefix = builtPlan.environment["WINEPREFIX"] else { return 2 }
    let serverPath = URL(fileURLWithPath: builtPlan.wineExecutablePath).deletingLastPathComponent().appendingPathComponent("wineserver").path
    // Both precede the server, which reads system.reg as it starts. Drive links write to it too.
    MetalRunnerPlanner.ensureDosdevicesDriveLinks(plan: builtPlan)
    hiveSeedsWaiting = try MetalRunnerPlanner.stashUnbootedHives(plan: builtPlan)
    if !hiveSeedsWaiting { registrations = PrefixRegistrations.begin(plan: builtPlan) }
    guard registrations != nil || !PrefixRegistrations.needsRecovery(prefix: prefix) else { throw POSIXError(.EBUSY) }
    try ownership.startServer(executable: serverPath, prefix: prefix, environment: builtPlan.environment)
} catch {
    registrations?.finish(succeeded: false, cancelled: true)
    fputs("EXEVERY_PREFIX_START_UNRESOLVED \(error)\n", stderr)
    control?.complete(clean:false)
    return 2
}
guard MetalRunnerPlanner.ensurePrefixInitializedAndHealthy(plan: builtPlan, ownedServer: ownership.ownedServer, ownership: ownership, hiveSeedsWaiting: hiveSeedsWaiting) else { return finish(2) }
if let update = registrations {
    var updated = false
    if let helper = try? ownership.spawnPrimary(executable: builtPlan.wineExecutablePath, arguments: PrefixRegistrations.arguments, environment: update.environment) {
        updated = helper.waitUntilExit(timeout: PrefixRegistrations.timeout) && helper.unresolved == nil && helper.terminationStatus == 0
        if !updated { _ = helper.stop() }
    }
    guard ownership.stopServerForRestart() else {
        // A stop was asked for, or the server did not end. The next start puts everything back.
        fputs("EXEVERY_PREFIX_REGISTRATIONS result=interrupted\n", stderr)
        return finish(2)
    }
    update.finish(succeeded: updated, cancelled: ownership.isCancelled)
    do {
        guard let prefix = builtPlan.environment["WINEPREFIX"], !PrefixRegistrations.needsRecovery(prefix: prefix) else { return finish(2) }
        let serverPath = URL(fileURLWithPath: builtPlan.wineExecutablePath).deletingLastPathComponent().appendingPathComponent("wineserver").path
        try ownership.startServer(executable: serverPath, prefix: prefix, environment: builtPlan.environment)
    } catch {
        fputs("EXEVERY_PREFIX_START_UNRESOLVED \(error)\n", stderr)
        return finish(2)
    }
    update.serverDidRestart()
    registrations = nil
}
if hiveSeedsWaiting {
    guard ownership.stopServerForRestart() else {
        fputs("EXEVERY_PREFIX_FIRST_BOOT_UNRESOLVED reason=server_restart_stop_failed\n", stderr)
        return finish(2)
    }
    guard MetalRunnerPlanner.mergeStashedHiveSeeds(plan: builtPlan) else { return finish(2) }
    do {
        guard let prefix = builtPlan.environment["WINEPREFIX"], !PrefixRegistrations.needsRecovery(prefix: prefix) else { return finish(2) }
        let serverPath = URL(fileURLWithPath: builtPlan.wineExecutablePath).deletingLastPathComponent().appendingPathComponent("wineserver").path
        try ownership.startServer(executable: serverPath, prefix: prefix, environment: builtPlan.environment)
    } catch {
        fputs("EXEVERY_PREFIX_START_UNRESOLVED \(error)\n", stderr)
        return finish(2)
    }
}
guard MetalRunnerPlanner.applyHostMetalRegistryIfNeeded(plan: builtPlan, run: {
    // may be the session's first command: see the limit
    ownership.runHelper(executable: builtPlan.wineExecutablePath, arguments: $0, environment: builtPlan.environment,
                        timeout: OwnedLaunch.helperTimeoutLimit)
}) else {
    fputs("EXEVERY_PREFIX_START_UNRESOLVED reason=registry_import_failed\n", stderr)
    return finish(2)
}
if let args = WineAddonPolicy.nativeDotnetRegistryArguments(environment: builtPlan.environment),
   // The session's first Wine command, so it also waits out the prefix boot,
   // which an auto-start service that never reports in can hold up for 30 s.
   !ownership.runHelper(executable: builtPlan.wineExecutablePath, arguments: args,
                        environment: builtPlan.environment, timeout: OwnedLaunch.helperTimeoutLimit) {
    fputs("EXEVERY_PREFIX_START_UNRESOLVED reason=dotnet_registry_update_failed\n", stderr)
    return finish(2)
}
if let args = WineAddonPolicy.mshtmlRegistrationArguments(environment: builtPlan.environment),
   !ownership.runHelper(executable: builtPlan.wineExecutablePath, arguments: args,
                        environment: builtPlan.environment, timeout: OwnedLaunch.helperTimeoutLimit) {
    // Not fatal: the app runs, only its embedded web pages stay empty.
    fputs("EXEVERY_MSHTML_REGISTER reason=helper_failed\n", stderr)
}
MetalRunnerPlanner.ensureWineMonoRegistered(plan: builtPlan, ownership: ownership)
MetalRunnerPlanner.ensureDosdevicesDriveLinks(plan: builtPlan)
let plan = builtPlan
func makeOwnedChild(plan: MetalLaunchPlan) throws -> OwnedChild {
    return try ownership.spawnPrimary(executable: MetalRunnerPlanner.namedLoaderPath(plan: plan), arguments: plan.arguments, environment: plan.environment)
}
let launchStart = Date()
let process: OwnedChild
do { process = try makeOwnedChild(plan: plan) }
catch { fputs("EXEVERY_PRIMARY_LAUNCH_FAILED \(error)\n", stderr); return finish(1) }
let governorTimer = MetalRunnerPlanner.startPerformanceGovernor(plan: plan, primaryProcessProvider: { ownership.currentPrimary })
// Kept for as long as the app runs: see MemoryGuard.
let memoryGuard = plan.environment["WINEPREFIX"].map {
    MemoryGuard.start(
        prefixPath: $0,
        physicalMemory: plan.environment["EXEVERY_MEMORY_GUARD_PHYSICAL_MB"].flatMap { UInt64($0) }.map { $0 * 1024 * 1024 },
        // A file holding the pressure level to act on, to exercise the guard.
        level: plan.environment["EXEVERY_MEMORY_GUARD_LEVEL_FILE"].map { path in
            { (try? String(contentsOfFile: path, encoding: .utf8)).flatMap { Int32($0.trimmingCharacters(in: .whitespacesAndNewlines)) } }
        })
}
defer { memoryGuard?.cancel() }
let launcherCloser = LauncherCloser.start(plan: plan)
defer { launcherCloser?.cancel() }
let macReadings = MacReadings.start()
defer { macReadings?.cancel() }
let gameSettingsSync = GameSettingsSync.start(environment: plan.environment)
defer { gameSettingsSync?.cancel() }
print("EXEVERY_WINE_READY pid=\(process.processIdentifier)"); fflush(stdout)
LauncherHandoff.startIfNeeded(plan: plan, launchStart: launchStart)
guard process.waitUntilExit(), process.unresolved == nil else { governorTimer.cancel(); _ = process.stop(); return finish(2) }
var exitCode = LauncherCloser.closedLauncher ? 0 : process.terminationStatus
MetalRunnerPlanner.stageClientShimIfNeeded(plan: plan)
if !LauncherCloser.closedLauncher, MetalRunnerPlanner.shouldRelaunchAfterClientUpdate(plan: plan, launchStart: launchStart) {
    do {
        let relaunched = try makeOwnedChild(plan: plan)
        print("EXEVERY_WINE_SELF_UPDATE_RELAUNCH pid=\(relaunched.processIdentifier)"); fflush(stdout)
        guard relaunched.waitUntilExit(), relaunched.unresolved == nil else { governorTimer.cancel(); _ = relaunched.stop(); return finish(2) }
        exitCode = relaunched.terminationStatus
    } catch { governorTimer.cancel(); return finish(1) }
}
let completed = MetalRunnerPlanner.waitForForegroundExitAndCleanupPrefix(plan: plan, ownedServer: ownership.ownedServer)
governorTimer.cancel()
if completed { MetalRunnerPlanner.startDxmtPipelinePreparation(plan: plan) }
return finish(completed ? exitCode : 2)
}
exit(runOwnedLaunch())
