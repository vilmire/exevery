import Darwin
import Foundation

/// DXMT reports a Metal presentedTime for normal, real and interpolated
/// frames. A zero is a dropped drawable. Discard pauses (e.g. minimization)
/// and don't count the first frame of an interval as an elapsed frame.
public struct DisplayFrameRate {
    private var last: Double?
    private var intervals = 0
    private var seconds = 0.0
    // A bounded 0.1 ms histogram. Do not retain individual frame timestamps.
    private var gapCounts: [Int: Int] = [:]

    public init() {}
    public mutating func add(_ lines: String) {
        for line in lines.split(separator: "\n") {
            let fields = line.split(separator: " ")
            guard fields.count == 3, ["n", "r", "i"].contains(fields[0]),
                  let t = Double(fields[1]), t.isFinite, t > 0 else { continue }
            if let last {
                let gap = t - last
                guard gap > 0 else { continue }
                if gap <= 1 {
                    seconds += gap
                    intervals += 1
                    gapCounts[max(1, Int((gap * 10_000).rounded())), default: 0] += 1
                }
            }
            last = t
        }
    }
    /// Reciprocal of the mean duration of the slowest 1% of shown frames.
    public var lowTenths: Int? {
        guard intervals >= 100, seconds >= 1 else { return nil }
        let target = (intervals + 99) / 100
        var remaining = target
        var ticks = 0
        for gap in gapCounts.keys.sorted(by: >) {
            let take = min(remaining, gapCounts[gap] ?? 0)
            ticks += take * gap
            remaining -= take
            if remaining == 0 { break }
        }
        return Int((Double(target) * 100_000 / Double(ticks)).rounded())
    }
    public var tenths: Int? {
        guard seconds >= 1 else { return nil }
        return Int((Double(intervals) * 10 / seconds).rounded())
    }
}

/// One private directory per opted-in environment launch. DXMT appends in
/// batches, so preserve partial lines across reads and file trims.
/// A native timer bounds scratch space even while WebKit is suspended.
final class ShellFrameStats: @unchecked Sendable {
    private struct Stream {
        var offset: off_t = 0
        var rate = DisplayFrameRate()
        var partial: [UInt8] = []
    }
    private let directory: URL
    private let lock = NSLock()
    private var streams: [pid_t: Stream] = [:]
    private let timer: DispatchSourceTimer
    private var finished = false
    private var exitSource: DispatchSourceProcess?
    var pattern: String { directory.appendingPathComponent("%p.frames").path }

    init?() {
        directory = FileManager.default.temporaryDirectory.appendingPathComponent("exevery-frames-" + UUID().uuidString)
        guard !directory.path.contains("%p"), directory.path.utf8.count < 980,
              mkdir(directory.path, 0o700) == 0 else { return nil }
        timer = DispatchSource.makeTimerSource(queue: DispatchQueue.global(qos: .utility))
        timer.schedule(deadline: .now() + 5, repeating: 5)
        timer.setEventHandler { [weak self] in self?.refresh() }
        timer.resume()
    }

    func watchRunner(_ pid: pid_t) {
        let source = DispatchSource.makeProcessSource(identifier: pid, eventMask: .exit, queue: .global(qos: .utility))
        source.setEventHandler { [weak self] in self?.finish() }
        exitSource = source
        source.resume()
        if kill(pid, 0) != 0 && errno == ESRCH { finish() }
    }

    deinit { finish() }

    private func finish() {
        lock.lock(); defer { lock.unlock() }
        guard !finished else { return }
        finished = true
        streams.removeAll()
        exitSource?.cancel()
        timer.cancel()
        try? FileManager.default.removeItem(at: directory)
    }

    private func refresh() {
        guard let names = try? FileManager.default.contentsOfDirectory(atPath: directory.path) else { return }
        for name in names where name.hasSuffix(".frames") {
            guard let pid = pid_t(name.dropLast(7)), pid > 0 else { continue }
            _ = reading(pid: pid)
        }
    }

    private var products: [pid_t: [String:String]] = [:]
    func product(pid: pid_t, inspect: () -> [String:String]?) -> [String:String]? {
        if let cached = lock.withLock({ products[pid] }) { return cached.isEmpty ? nil : cached }
        let result = inspect()
        lock.withLock { products[pid] = result ?? [:] }
        return result
    }

    func reading(pid: pid_t) -> DisplayFrameRate? {
        lock.lock(); defer { lock.unlock() }
        guard !finished else { return nil }
        let path = directory.appendingPathComponent("\(pid).frames").path
        let fd = open(path, O_RDWR | O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)
        guard fd >= 0 else { return nil }
        defer { close(fd) }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG, info.st_nlink == 1,
              info.st_uid == getuid() else { return nil }
        var stream = streams[pid] ?? Stream()
        let size = info.st_size
        let count = min(512 * 1024, size - stream.offset)
        guard count > 0 else { return stream.rate }
        var bytes = [UInt8](repeating: 0, count: Int(count))
        let n = pread(fd, &bytes, bytes.count, stream.offset)
        guard n > 0 else { return stream.rate }
        stream.offset += off_t(n)
        // stdio often flushes in the middle of a line. Keep that tail even
        // when trimming the file, and never parse an incomplete timestamp.
        stream.partial.append(contentsOf: bytes.prefix(n))
        if let end = stream.partial.lastIndex(of: 10) {
            stream.rate.add(String(decoding: stream.partial[...end], as: UTF8.self))
            stream.partial = Array(stream.partial.dropFirst(end + 1))
        }
        if stream.partial.count > 1024 { stream.partial = [] }
        // The writer uses O_APPEND. Never truncate a file still being read
        // or one to which a new batch has already been appended.
        if stream.offset >= 256 * 1024, lseek(fd, 0, SEEK_END) == stream.offset, ftruncate(fd, 0) == 0 {
            stream.offset = 0
        }
        streams[pid] = stream
        return stream.rate
    }
}

extension ShellHTTPBridge {
    public func launchWithFrameStats(instanceID: String, args: [String], enabled: Bool) -> ShellHTTPResponse {
        let stats = enabled ? ShellFrameStats() : nil
        let response = proxyExeveryCore(args: args, responseFormat: .json, presentStats: stats?.pattern)
        let ok = response.statusCode == 200
        if ok {
            // A forwarded request keeps the existing runner and its stats directory.
            if let result = try? JSONSerialization.jsonObject(with: response.body) as? [String: Any],
               let pid = (result["pid"] as? NSNumber)?.int32Value, pid > 0 {
                frameLock.withLock { frameSessions[instanceID] = stats }
                stats?.watchRunner(pid)
            }
        }
        return response
    }
}
