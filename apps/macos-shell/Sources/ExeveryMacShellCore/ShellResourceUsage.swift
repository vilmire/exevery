import Darwin
import Foundation
import IOKit

/// What a Windows environment is using right now: the CPU and memory of its
/// own processes, and the Mac's GPU load. macOS gives no per-process GPU
/// figure to an unprivileged program, so the GPU number is the whole Mac's.
public enum ShellResourceUsage {
    // No machine name, serial, full OS build or persistent device identifier.
    static let compatibilityHost: [String: any Sendable]? = {
        var bytes = [CChar](repeating: 0, count: 128)
        var size = bytes.count
        guard sysctlbyname("machdep.cpu.brand_string", &bytes, &size, nil, 0) == 0,
              let rev = ShellRuntimePaths.hostMetalDefaultRevision.split(separator: "r").last,
              let runtime = Int(rev) else { return nil }
        let model = String(decoding: bytes.prefix(while: { $0 != 0 }).map { UInt8(bitPattern: $0) }, as: UTF8.self)
        guard model.range(of: #"^Apple M[1-9][0-9]?( Pro| Max| Ultra)?$"#, options: .regularExpression) != nil else { return nil }
        return ["chip": String(model.dropFirst(6)), "macos": ProcessInfo.processInfo.operatingSystemVersion.majorVersion,
                "memory_gb": Int(ProcessInfo.processInfo.physicalMemory >> 30), "runtime": runtime]
    }()

    public struct ProcessUsage: Equatable {
        /// Tenths of a percent of one core, summed (so more than 1000 with
        /// several busy threads, as Activity Monitor shows it). nil until a
        /// second look gives an interval to measure over.
        public let cpuPercentX10: Int?
        /// Physical footprint, the figure Activity Monitor calls Memory.
        public let memoryBytes: UInt64
        public let processCount: Int
    }

    private struct Sample { let cpuNanos: UInt64; let uptime: TimeInterval }
    private static let lock = NSLock()
    /// Previous readings, kept apart for each asker: the whole-Mac total and
    /// one app's popover read the same processes at different moments, and a
    /// shared table would measure one's CPU over the few milliseconds since
    /// the other looked.
    nonisolated(unsafe) private static var lastSamples: [String: [pid_t: Sample]] = [:]
    private static let timebase: (numer: UInt64, denom: UInt64) = {
        var info = mach_timebase_info_data_t()
        mach_timebase_info(&info)
        return (UInt64(max(info.numer, 1)), UInt64(max(info.denom, 1)))
    }()

    /// CPU time (nanoseconds) and footprint of one process, or nil if it has
    /// gone or is not ours to read.
    static func read(_ pid: pid_t) -> (cpuNanos: UInt64, memoryBytes: UInt64)? {
        var info = rusage_info_v4()
        let rc = withUnsafeMutablePointer(to: &info) { pointer in
            pointer.withMemoryRebound(to: rusage_info_t?.self, capacity: 1) { proc_pid_rusage(pid, RUSAGE_INFO_V4, $0) }
        }
        guard rc == 0 else { return nil }
        // rusage times are in Mach time units, which are not nanoseconds on
        // Apple silicon.
        let ticks = info.ri_user_time &+ info.ri_system_time
        return (ticks / timebase.denom * timebase.numer + ticks % timebase.denom * timebase.numer / timebase.denom,
                info.ri_phys_footprint)
    }

    /// The summed usage of `pids`. CPU is measured since the previous call
    /// that saw the same process; a process seen for the first time adds its
    /// memory but no CPU yet.
    public static func usage(of pids: [pid_t], scope: String = "",
                             uptime: TimeInterval = ProcessInfo.processInfo.systemUptime) -> ProcessUsage {
        lock.lock(); defer { lock.unlock() }
        let previous = lastSamples[scope] ?? [:]
        var memory: UInt64 = 0, count = 0, cpuX10 = 0.0, measured = false
        var seen: [pid_t: Sample] = [:]
        for pid in Set(pids) {
            guard let now = read(pid) else { continue }
            count += 1
            memory &+= now.memoryBytes
            if let before = previous[pid], uptime > before.uptime, now.cpuNanos >= before.cpuNanos {
                cpuX10 += Double(now.cpuNanos - before.cpuNanos) / ((uptime - before.uptime) * 1_000_000_000) * 1000
                measured = true
            }
            seen[pid] = Sample(cpuNanos: now.cpuNanos, uptime: uptime)
        }
        // Only what was just read is kept, so a table cannot outgrow its
        // processes; a scope nobody asks about any more is dropped below.
        lastSamples[scope] = seen
        if lastSamples.count > 64 { lastSamples = lastSamples.filter { $0.key == scope || $0.key.isEmpty } }
        return ProcessUsage(cpuPercentX10: measured ? Int(cpuX10.rounded()) : nil, memoryBytes: memory, processCount: count)
    }

    /// The busiest GPU's "Device Utilization %", as the system reports it for
    /// the whole Mac; nil when no accelerator publishes it.
    public static func gpuUtilizationPercent() -> Int? {
        var iterator: io_iterator_t = 0
        guard IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("IOAccelerator"), &iterator) == KERN_SUCCESS else {
            return nil
        }
        defer { IOObjectRelease(iterator) }
        var highest: Int?
        while true {
            let service = IOIteratorNext(iterator)
            guard service != 0 else { break }
            defer { IOObjectRelease(service) }
            guard let stats = IORegistryEntryCreateCFProperty(service, "PerformanceStatistics" as CFString, kCFAllocatorDefault, 0)?
                    .takeRetainedValue() as? [String: Any],
                  let value = (stats["Device Utilization %"] as? NSNumber)?.intValue else { continue }
            highest = max(highest ?? 0, min(max(value, 0), 100))
        }
        return highest
    }
}

extension ShellHTTPBridge {
    /// `GET /containers/usage`: what the environment's processes use now.
    func handleContainerUsage(instanceID: String, identify: Bool) -> ShellHTTPResponse {
        guard let dir = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return errorResponse(statusCode: 400, code: "invalid_instance_id", message: "Invalid instance ID.")
        }
        let prefix = resolveHostMetalPrefixPath(instanceID: instanceID)
        let processes = Self.snapshotActiveWineProcesses().filter {
            Self.processBelongsToPrefix(processPrefix: $0.prefix, processCwd: $0.cwd, targetPrefixPath: prefix)
        }
        let usage = ShellResourceUsage.usage(of: processes.map(\.pid), scope: "instance:" + instanceID)
        var object = Self.usageObject(usage)
        object["instance_id"] = instanceID
        object["compatibility_host"] = ShellResourceUsage.compatibilityHost
        if let stats = frameLock.withLock({ frameSessions[instanceID] }),
           let data = try? Data(contentsOf: dir.appendingPathComponent("registrations.json")),
           let store = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
           let regs = store["registrations"] as? [[String: Any]] {
            var products: [[String:Any]] = []
            var rates: [String: Int] = [:]
            var lows: [String: Int] = [:]
            for proc in processes where !proc.isRunner {
                let check = Self.isForegroundWineClient(argv: proc.argv)
                guard check.isForeground, let exe = check.exeBasename,
                      let rate = stats.reading(pid: proc.pid), let fps = rate.tenths else { continue }
                let match = Self.matchActiveRegistration(foregroundExes: [exe], foregroundArgvs: [proc.argv],
                          registrations: regs, primaryRegistrationID: store["primary_registration_id"] as? String).id
                if identify, let product = stats.product(pid: proc.pid, inspect: {
                    observedProduct(proc, exe: exe, dir: dir, prefix: prefix)
                }) {
                    var item: [String:Any] = product
                    item["registration"] = match
                    item["exe"] = exe
                    item["fps"] = fps
                    item["low"] = rate.lowTenths
                    products.append(item)
                }
                guard let id = match else { continue }
                if fps > rates[id, default: 0] {
                    rates[id] = fps
                    lows[id] = rate.lowTenths
                }
            }
            if identify { object["game_products"] = products }
            if !rates.isEmpty { object["display_fps_x10"] = rates }
            if !lows.isEmpty { object["low_fps_x10"] = lows }
        }
        return jsonResponse(statusCode: 200, object: object)
    }

    /// `GET /system/usage`: everything Exevery is running, and the Mac's GPU
    /// load (which macOS reports for the whole Mac only).
    func handleSystemUsage() -> ShellHTTPResponse {
        let pids = Self.snapshotActiveWineProcesses().map(\.pid)
        var object = Self.usageObject(ShellResourceUsage.usage(of: pids, scope: "system"))
        if let gpu = ShellResourceUsage.gpuUtilizationPercent() { object["gpu_percent"] = gpu }
        return jsonResponse(statusCode: 200, object: object)
    }

    /// With the Mac's core count and memory, so a meter can show a share.
    private static func usageObject(_ usage: ShellResourceUsage.ProcessUsage) -> [String: Any] {
        var object: [String: Any] = [
            "ok": true, "process_count": usage.processCount, "memory_bytes": usage.memoryBytes,
            "cpu_cores": ProcessInfo.processInfo.activeProcessorCount,
            "memory_total_bytes": ProcessInfo.processInfo.physicalMemory,
        ]
        if let cpu = usage.cpuPercentX10 { object["cpu_percent_x10"] = cpu }
        return object
    }
}
