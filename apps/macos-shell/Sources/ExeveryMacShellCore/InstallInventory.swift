import Darwin
import Foundation

/// A baseline lives in the bridge that dispatched the install. It grants no
/// filesystem access and never authorizes a launch or a cleanup.
final class InstallInventory: @unchecked Sendable {
    struct Stamp: Equatable {
        let device: dev_t
        let inode: ino_t
        let size: off_t
        let seconds, nanos: Int

        init?(_ path: String) {
            var info = stat()
            guard lstat(path, &info) == 0, info.st_mode & S_IFMT == S_IFREG else { return nil }
            device = info.st_dev
            inode = info.st_ino
            size = info.st_size
            seconds = info.st_ctimespec.tv_sec
            nanos = info.st_ctimespec.tv_nsec
        }
    }

    struct Snapshot {
        let began = ProcessInfo.processInfo.systemUptime
        var files = [String:Stamp]()
        var complete = true
        var executions = [String:UInt64]()

        mutating func record(path:String, started:UInt64) {
            let parts = path.components(separatedBy:"/")
            guard parts.count >= 3, parts.first == "C:", parts[1].lowercased() != "windows",
                  !parts.dropFirst().contains(where:{ $0.isEmpty || $0 == "." || $0 == ".." || $0.contains(":") }),
                  path.lowercased().hasSuffix(".exe"), executions.count < 500 else { return }
            executions[path] = max(executions[path] ?? 0, started)
        }

        func executed(_ path:String, now:Stamp) -> Bool {
            guard let start = executions[path], now.seconds >= 0 else { return false }
            return start >= UInt64(now.seconds) * 1_000_000 + UInt64(now.nanos / 1000)
        }

        func change(_ path: String, now: Stamp) -> String {
            guard complete else { return "unknown" }
            guard let old = files[path] else { return "created" }
            if old.device != now.device || old.inode != now.inode { return "replaced" }
            return old == now ? "unchanged" : "modified"
        }
    }

    private let lock = NSLock()
    private var snapshots = [String:Snapshot]()

    func save(_ snapshot: Snapshot, for key: String) {
        lock.withLock {
            snapshots[key] = snapshot
            if snapshots.count > 16, let first = snapshots.min(by:{ $0.value.began < $1.value.began }) {
                snapshots.removeValue(forKey:first.key)
            }
        }
    }

    func observe(_ key:String, prefix:String) -> DispatchSourceTimer? {
        guard let baseline = before(key), baseline.complete else { return nil }
        let generation = baseline.began
        let since = UInt64(Date().timeIntervalSince1970 * 1_000_000)
        let source = DispatchSource.makeTimerSource(queue:DispatchQueue(label:"install.programs",qos:.utility))
        source.schedule(deadline:.now(),repeating:.milliseconds(500),leeway:.milliseconds(50))
        source.setEventHandler { [weak self] in
            guard let self, ProcessInfo.processInfo.systemUptime - generation < 7200 else { return }
            let clients = PrefixResidualCensus.observedClients(inPrefix:prefix)
            guard !clients.isEmpty else { return }
            lock.withLock {
                guard snapshots[key]?.began == generation else { return }
                for client in clients where client.started >= since {
                    if let path = client.arguments.first { snapshots[key]?.record(path:path, started:client.started) }
                }
            }
        }
        source.resume()
        return source
    }

    func before(_ key: String) -> Snapshot? {
        lock.withLock {
            guard let snapshot = snapshots[key], ProcessInfo.processInfo.systemUptime - snapshot.began < 7200 else { return nil }
            return snapshot
        }
    }
}
