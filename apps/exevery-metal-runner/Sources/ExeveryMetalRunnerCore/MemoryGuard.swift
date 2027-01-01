import Darwin
import Foundation

/// Keeps a Windows program from taking the Mac down with it.
///
/// macOS does not stop an app that uses too much memory; it compresses and swaps
/// until nothing answers, and then the kernel's watchdog restarts the Mac. The runner
/// owns the app's processes, so it watches them.
///
/// Before that point it pauses the largest one and asks the user. A paused game asks
/// for no more memory, macOS can move what it holds to disk, and the user can close
/// something else and play on. It is closed unasked in one case only: paused for a
/// while, memory still critical and no disk left to swap to.
public enum MemoryGuard {
    public struct ProcessUsage: Equatable {
        public let pid: pid_t
        public let footprint: UInt64
        public init(pid: pid_t, footprint: UInt64) { self.pid = pid; self.footprint = footprint }
    }

    public enum Reason: String { case criticalPressure = "critical_pressure", footprintOverMemory = "footprint_over_memory" }

    public struct Verdict: Equatable {
        public let victim: ProcessUsage
        public let reason: Reason
    }

    /// macOS's own memory pressure level for "critical".
    public static let criticalLevel: Int32 = 4
    /// Consecutive checks a condition must hold, so one spike stops nothing.
    public static let sustainedChecks = 2

    /// How long a game the user let go on is left alone, in checks.
    public static let graceChecks = 15
    /// Critical checks in a row, with a game paused, before the last resort.
    public static let lastResortChecks = 15
    /// Free disk below which macOS has nowhere left to swap to.
    public static let swapDiskFloor: UInt64 = 1 << 30

    /// Which process to pause, if any.
    ///
    /// - The system has said memory is critical for `sustainedChecks` checks
    ///   in a row, and the app's largest process holds at least a quarter of
    ///   the Mac's memory (so it is this app's doing, not another's).
    /// - Or the app's largest process alone has held more than all of the
    ///   Mac's memory for as long, with macOS short of memory
    ///   (`overMemoryChecks` counts only those). A process can hold that much
    ///   untouched and compressed while memory is fine.
    public static func verdict(
        criticalChecks: Int, overMemoryChecks: Int, processes: [ProcessUsage], physicalMemory: UInt64
    ) -> Verdict? {
        guard physicalMemory > 0, let largest = processes.max(by: { $0.footprint < $1.footprint }) else { return nil }
        if overMemoryChecks >= sustainedChecks, largest.footprint > physicalMemory {
            return Verdict(victim: largest, reason: .footprintOverMemory)
        }
        if criticalChecks >= sustainedChecks, largest.footprint >= physicalMemory / 4 {
            return Verdict(victim: largest, reason: .criticalPressure)
        }
        return nil
    }

    /// Whether a check counts towards `overMemoryChecks`.
    public static func isOverMemory(level: Int32, largest: UInt64, physicalMemory: UInt64) -> Bool {
        level > 1 && largest > physicalMemory
    }

    /// Whether a paused game has to be closed after all.
    public static func needsLastResort(criticalChecksWhilePaused: Int, swapDiskFree: UInt64) -> Bool {
        criticalChecksWhilePaused >= lastResortChecks && swapDiskFree < swapDiskFloor
    }

    /// Free space on the volume macOS keeps its swap files on.
    static func swapDiskFree() -> UInt64 {
        var info = statfs()
        guard statfs("/System/Volumes/VM", &info) == 0 || statfs("/", &info) == 0 else { return .max }
        return UInt64(info.f_bavail) * UInt64(info.f_bsize)
    }

    /// Whether `pid` is still the process that was paused: it is stopped, and
    /// only this guard stops one.
    static func isPaused(_ pid: pid_t) -> Bool {
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout<proc_bsdinfo>.size)
        return proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size) == size && info.pbi_status == UInt32(SSTOP)
    }

    public static func pressureLevel() -> Int32 {
        var level: Int32 = 0
        var size = MemoryLayout<Int32>.size
        return sysctlbyname("kern.memorystatus_vm_pressure_level", &level, &size, nil, 0) == 0 ? level : 0
    }

    public static func footprint(of pid: pid_t) -> UInt64? {
        var info = rusage_info_v4()
        let result = withUnsafeMutablePointer(to: &info) { pointer in
            pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
        }
        return result == 0 ? info.ri_phys_footprint : nil
    }

    /// A game the guard paused, and the question on screen about it.
    private final class Paused {
        let pid: pid_t
        let name: String
        let prompt: MemoryGuardPrompt
        var criticalChecks = 0
        var normalChecks = 0
        init(pid: pid_t, name: String, prompt: MemoryGuardPrompt) { self.pid = pid; self.name = name; self.prompt = prompt }
    }

    /// Keeps the checks going until it is cancelled.
    public final class Watch {
        private let timer: DispatchSourceTimer
        private let queue: DispatchQueue
        private let release: () -> Void
        fileprivate init(timer: DispatchSourceTimer, queue: DispatchQueue, release: @escaping () -> Void) {
            self.timer = timer; self.queue = queue; self.release = release
        }
        /// Ends the watch and lets a paused game go on: nothing would later.
        public func cancel() { queue.sync { timer.cancel(); release() } }
    }

    /// Checks every two seconds until the returned watch is cancelled.
    /// `physicalMemory` and `level` replace the Mac's memory size and pressure
    /// level when given.
    public static func start(
        prefixPath: String, wineLoaderPath: String? = nil, physicalMemory: UInt64? = nil,
        level levelOverride: (() -> Int32?)? = nil
    ) -> Watch {
        let queue = DispatchQueue(label: "com.exevery.metal.memory-guard", qos: .userInitiated)
        let timer = DispatchSource.makeTimerSource(queue: queue)
        let physical = physicalMemory ?? ProcessInfo.processInfo.physicalMemory
        var criticalChecks = 0
        var overMemoryChecks = 0
        var tick = 0
        var quietUntil = 0
        var usages: [ProcessUsage] = []
        var paused: Paused?
        func log(_ event: String, _ pid: pid_t, _ name: String, _ footprint: UInt64, _ reason: String) {
            fputs(
                "EXEVERY_METAL_MEMORY_GUARD \(event) pid=\(pid) name=\"\(name)\" footprint_mb=\(footprint >> 20) "
                    + "physical_mb=\(physical >> 20) reason=\(reason) at_unix=\(Int(Date().timeIntervalSince1970))\n", stderr)
        }
        func finish(_ game: Paused, _ event: String, _ reason: String) {
            let held = footprint(of: game.pid) ?? 0
            if isPaused(game.pid) {
                log(event, game.pid, game.name, held, reason)
                kill(game.pid, event == "resumed" ? SIGCONT : SIGKILL)
            }
            game.prompt.dismiss()
            paused = nil
            criticalChecks = 0
            overMemoryChecks = 0
            usages = []
            quietUntil = tick + graceChecks
        }
        timer.schedule(deadline: .now() + 5, repeating: 2)
        timer.setEventHandler {
            tick += 1
            let level = levelOverride?() ?? pressureLevel()
            if let game = paused {
                game.criticalChecks = level >= criticalLevel ? game.criticalChecks + 1 : 0
                game.normalChecks = level <= 1 ? game.normalChecks + 1 : 0
                if !isPaused(game.pid) {
                    // Ended, or let go on, by someone else.
                    finish(game, "resumed", "not_paused")
                } else if let answer = game.prompt.answer {
                    finish(game, answer == .close ? "closed" : "resumed", "user")
                } else if game.normalChecks >= sustainedChecks {
                    finish(game, "resumed", "memory_normal")
                } else if needsLastResort(criticalChecksWhilePaused: game.criticalChecks, swapDiskFree: swapDiskFree()) {
                    finish(game, "stopped", Reason.criticalPressure.rawValue)
                }
                return
            }
            criticalChecks = level >= criticalLevel ? criticalChecks + 1 : 0
            // Listing the app's processes starts ps, so it is done every
            // fourth check while memory is fine and every check once it is not.
            if level > 1 || tick % 4 == 0 || usages.isEmpty {
                let census = MetalRunnerPlanner.inspectPrefixProcesses(
                    prefixPath: prefixPath, backgroundOnlyExes: [], wineLoaderPath: wineLoaderPath)
                usages = (census.foregroundPids + census.backgroundPids).compactMap { pid in
                    footprint(of: pid).map { ProcessUsage(pid: pid, footprint: $0) }
                }
            } else {
                usages = usages.compactMap { usage in footprint(of: usage.pid).map { ProcessUsage(pid: usage.pid, footprint: $0) } }
            }
            let largest = usages.map(\.footprint).max() ?? 0
            overMemoryChecks = isOverMemory(level: level, largest: largest, physicalMemory: physical) ? overMemoryChecks + 1 : 0
            guard tick >= quietUntil, let verdict = verdict(
                criticalChecks: criticalChecks, overMemoryChecks: overMemoryChecks, processes: usages, physicalMemory: physical
            ) else { return }
            var buffer = [CChar](repeating: 0, count: 1024)
            proc_name(verdict.victim.pid, &buffer, UInt32(buffer.count))
            let name = String(cString: buffer)
            guard kill(verdict.victim.pid, SIGSTOP) == 0 else { return }
            log("paused", verdict.victim.pid, name, verdict.victim.footprint, verdict.reason.rawValue)
            paused = Paused(pid: verdict.victim.pid, name: name, prompt: MemoryGuardPrompt(game: name))
        }
        timer.resume()
        return Watch(timer: timer, queue: queue) { if let game = paused { finish(game, "resumed", "runner_ended") } }
    }
}
