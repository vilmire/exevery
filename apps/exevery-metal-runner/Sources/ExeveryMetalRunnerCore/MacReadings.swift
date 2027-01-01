import Foundation
import notify

/// The two overlays consume the same sample. Missing readings are zero.
/// Temperatures are whole degrees, frequency MHz, power tenths of a watt
/// plus one (zero watts is valid), and memory use in 16 MiB units.
struct MacReading: Decodable {
    struct Temperature: Decodable { let cpu_temp_avg, gpu_temp_avg: Double? }
    struct Memory: Decodable {
        let ram_usage, swap_usage, ram_compressed: UInt64?
        let pressure_percent: Double?
    }
    let temp: Temperature?
    let memory: Memory?
    let gpu_freq_mhz, gpu_power, pcpu_freq_mhz, ecpu_freq_mhz, cpu_power, chip_power: Double?
    let gpu_mem_in_use: UInt64?

    func packed(thermal: ProcessInfo.ThermalState) -> (base: UInt64, processor: UInt64, memory: UInt64)? {
        func field(_ number: Double?, scale: Double = 1, offset: Double = 0, limit: Double) -> UInt64 {
            guard let number, number.isFinite, number >= 0 else { return 0 }
            let value = (number * scale).rounded() + offset
            return value <= limit ? UInt64(value) : 0
        }
        let cpu = field(temp?.cpu_temp_avg, limit: 200)
        let gpu = field(temp?.gpu_temp_avg, limit: 200)
        let mhz = field(gpu_freq_mhz, limit: 8191)
        let power = field(gpu_power, scale: 10, offset: 1, limit: 4095)
        let ram = field(memory?.ram_usage.map { Double($0) }, scale: 1.0 / 16_777_216, limit: 131071)
        let values = cpu | gpu << 8 | mhz << 16 | power << 29 | ram << 41
        let p = field(pcpu_freq_mhz, limit: 8191)
        let e = field(ecpu_freq_mhz, limit: 8191)
        let cpuWatts = field(cpu_power, scale: 10, offset: 1, limit: 4095)
        let chipWatts = field(chip_power, scale: 10, offset: 1, limit: 4095)
        let processor = p | e << 13 | cpuWatts << 26 | chipWatts << 38
        func units(_ bytes: UInt64?) -> UInt64 {
            field(bytes.map { Double($0) }, scale: 1.0 / 16_777_216, offset: 1, limit: 131071)
        }
        let pressure = field(memory?.pressure_percent, offset: 1, limit: 101)
        let usage = units(gpu_mem_in_use) | units(memory?.swap_usage) << 17
            | units(memory?.ram_compressed) << 34 | pressure << 51
        guard values | processor | usage != 0 else { return nil }
        let heat: UInt64
        switch thermal {
        case .nominal: heat = 1
        case .fair: heat = 2
        case .serious: heat = 3
        case .critical: heat = 4
        @unknown default: heat = 0
        }
        return (values | heat << 58, processor, usage)
    }
}

/// A visible panel renews interest once a second. No frame waits on a sensor,
/// and a closed or crashed client cannot leave a sampler running indefinitely.
public final class MacReadings: @unchecked Sendable {
    private let queue = DispatchQueue(label: "com.exevery.mac-readings", qos: .utility)
    private let helper: URL
    private let channel: String
    private var request: Int32 = -1
    private var output: Int32 = -1
    private var base: Int32 = -1
    private var processor: Int32 = -1
    private var memory: Int32 = -1
    private var lock: Int32 = -1
    private var child: Process?
    private var reader: DispatchSourceRead?
    private var watchdog: DispatchSourceTimer?
    private var pending = Data()
    private var demand = ContinuousClock.now
    private var last = ContinuousClock.now
    private var retry = ContinuousClock.now
    private var delivered = 0

    static func bundledHelper(_ executable: URL) -> URL? {
        let runner = executable.resolvingSymlinksInPath()
        let contents = runner.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        guard contents.lastPathComponent == "Contents", contents.deletingLastPathComponent().pathExtension == "app",
              runner.path == contents.appendingPathComponent("Resources/bin/exevery-metal-runner").path else { return nil }
        let file = contents.appendingPathComponent("Helpers/macmon")
        guard file.resolvingSymlinksInPath().path == file.path,
              (try? file.resourceValues(forKeys: [.isRegularFileKey]).isRegularFile) == true,
              FileManager.default.isExecutableFile(atPath: file.path) else { return nil }
        return file
    }

    public static func start() -> MacReadings? {
        guard let executable = Bundle.main.executableURL, let helper = bundledHelper(executable) else { return nil }
        return MacReadings(helper: helper, channel: "user.uid.\(getuid()).com.exevery.metrics.v2")
    }

    init?(helper: URL, channel: String) {
        self.helper = helper
        self.channel = channel
        guard notify_register_check(channel + ".sample", &output) == 0 else { return nil }
        guard notify_register_dispatch(channel + ".request", &request, queue, { [weak self] _ in
            self?.renew()
        }) == 0 else {
            notify_cancel(output)
            return nil
        }
    }

    private func closeOutputs() {
        for token in [base, processor, memory] where token >= 0 { notify_cancel(token) }
        base = -1
        processor = -1
        memory = -1
    }

    public func cancel() {
        queue.sync {
            guard request >= 0 else { return }
            notify_cancel(request)
            request = -1
            stop()
            notify_cancel(output)
        }
    }

    private func renew() {
        guard request >= 0 else { return }
        demand = .now
        guard child == nil, lock < 0, demand >= retry else { return }
        // Concurrent environments share a bundled helper. Never wait for a peer.
        let fd = open(helper.path, O_RDONLY | O_CLOEXEC | O_NOFOLLOW)
        guard fd >= 0 else { return }
        guard flock(fd, LOCK_EX | LOCK_NB) == 0 else { close(fd); return }
        lock = fd
        guard notify_register_check(channel + ".base", &base) == 0,
              notify_register_check(channel + ".processor", &processor) == 0,
              notify_register_check(channel + ".memory", &memory) == 0 else {
            stop(failed: true)
            return
        }
        let process = Process()
        let pipe = Pipe()
        process.executableURL = helper
        process.arguments = ["pipe", "-i", "1000", "-s", "3600"]
        process.environment = ["LC_ALL": "C"]
        process.currentDirectoryURL = URL(fileURLWithPath: "/")
        process.qualityOfService = .utility
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = pipe
        process.standardError = FileHandle.nullDevice
        do { try process.run() } catch { stop(failed: true); return }
        child = process
        last = .now
        delivered = 0
        let handle = pipe.fileHandleForReading
        let source = DispatchSource.makeReadSource(fileDescriptor: handle.fileDescriptor, queue: queue)
        source.setEventHandler { [weak self, weak process] in
            guard let self, let process, self.child === process else { return }
            self.readNext(handle)
        }
        source.setCancelHandler { try? handle.close() }
        reader = source
        source.resume()
        let timer = DispatchSource.makeTimerSource(queue: queue)
        timer.schedule(deadline: .now() + 1, repeating: 1, leeway: .milliseconds(100))
        timer.setEventHandler { [weak self, weak process] in
            guard let self, let process, self.child === process else { return }
            if self.demand.duration(to: .now) >= .seconds(3) {
                self.stop()
            } else if self.last.duration(to: .now) >= .seconds(4) {
                self.stop(failed: true)
            }
        }
        watchdog = timer
        timer.resume()
    }

    private func readNext(_ input: FileHandle) {
        var buffer = [UInt8](repeating: 0, count: 8192)
        let n = read(input.fileDescriptor, &buffer, buffer.count)
        if n < 0 && errno == EINTR { return }
        guard n > 0 else { stop(failed: delivered < 3600); return }
        pending.append(contentsOf: buffer.prefix(n))
        while let end = pending.firstIndex(of: 10) {
            guard pending.distance(from: pending.startIndex, to: end) <= 65536,
                  let sample = try? JSONDecoder().decode(MacReading.self, from: pending[..<end]),
                  let value = sample.packed(thermal: ProcessInfo.processInfo.thermalState)
            else { stop(failed: true); return }
            pending.removeSubrange(...end)
            last = .now
            delivered += 1
            // Invalidate before replacing any word. Readers accept only a stable,
            // fresh monotonic timestamp on both sides of their snapshot.
            if notify_set_state(output, 0) == 0,
               notify_set_state(base, value.base) == 0,
               notify_set_state(processor, value.processor) == 0,
               notify_set_state(memory, value.memory) == 0,
               notify_set_state(output, clock_gettime_nsec_np(CLOCK_MONOTONIC)) == 0 {
                notify_post(channel + ".sample")
            }
        }
        if pending.count > 65536 { stop(failed: true) }
    }

    private func stop(failed: Bool = false) {
        closeOutputs()
        watchdog?.cancel()
        watchdog = nil
        reader?.cancel()
        reader = nil
        pending.removeAll()
        if let child, child.isRunning { child.terminate() }
        child = nil
        if failed {
            // Hold the lease through backoff so another runner cannot immediately
            // restart a missing sensor or a stalled helper.
            retry = .now + .seconds(30)
            let held = lock
            queue.asyncAfter(deadline: .now() + 30) { [weak self] in
                guard let self, self.lock == held, self.child == nil else { return }
                self.release()
            }
        } else {
            release()
        }
    }

    private func release() {
        if lock >= 0 { close(lock); lock = -1 }
    }
}
