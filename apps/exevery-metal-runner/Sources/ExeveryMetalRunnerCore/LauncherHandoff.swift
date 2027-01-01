import Foundation

/// A client may accept a request only after its startup log reports readiness.
public enum LauncherHandoff {
    public static func execArgument(arguments: [String]) -> String? {
        guard let exe = arguments.first?.replacingOccurrences(of: "\\", with: "/").lowercased(),
              exe.hasSuffix("/" + RunnerPolicy.handoffClient) || exe == RunnerPolicy.handoffClient else { return nil }
        return arguments.dropFirst().first { arg in
            guard arg.hasPrefix(RunnerPolicy.handoffPrefix) else { return false }
            return !arg.dropFirst(RunnerPolicy.handoffPrefix.count).trimmingCharacters(in: .whitespaces).isEmpty
        }
    }

    public static func logState(_ text: String) -> (ready: Bool, gameStarted: Bool) {
        let ready = text.contains(RunnerPolicy.readyMarker)
        let started = text.contains(RunnerPolicy.startedGroup) && RunnerPolicy.startedMarkers.contains { text.contains($0) }
        return (ready, started)
    }

    static func currentLog(prefix: String, since: Date) -> URL? {
        let fm = FileManager.default
        let users = URL(fileURLWithPath: prefix).appendingPathComponent("drive_c/users")
        guard let names = try? fm.contentsOfDirectory(atPath: users.path) else { return nil }
        var best: (url: URL, date: Date)?
        for name in names {
            let logs = users.appendingPathComponent(name).appendingPathComponent(RunnerPolicy.logFolder)
            guard let files = try? fm.contentsOfDirectory(atPath: logs.path) else { continue }
            for file in files where file.hasPrefix(RunnerPolicy.logPrefix) && file.hasSuffix(RunnerPolicy.logSuffix) {
                let url = logs.appendingPathComponent(file)
                guard let date = (try? fm.attributesOfItem(atPath: url.path))?[.modificationDate] as? Date,
                      date >= since.addingTimeInterval(-5) else { continue }
                if best == nil || date > best!.date { best = (url, date) }
            }
        }
        return best?.url
    }

    /// Replay at most once, and only if the client has not already acted.
    @discardableResult
    public static func startIfNeeded(plan: MetalLaunchPlan, launchStart: Date, timeout: TimeInterval = 300) -> Thread? {
        guard let execArg = execArgument(arguments: plan.arguments),
              let exe = plan.arguments.first,
              let prefix = plan.environment["WINEPREFIX"], !prefix.isEmpty else { return nil }
        let thread = Thread {
            let deadline = launchStart.addingTimeInterval(timeout)
            while Date() < deadline {
                Thread.sleep(forTimeInterval: 2)
                guard let log = currentLog(prefix: prefix, since: launchStart),
                      let text = try? String(contentsOf: log, encoding: .utf8) else { continue }
                let state = logState(text)
                if state.gameStarted { return }
                guard state.ready else { continue }
                // Let the start-up selection settle before asking again.
                Thread.sleep(forTimeInterval: 3)
                if let again = try? String(contentsOf: log, encoding: .utf8), logState(again).gameStarted { return }
                let process = Process()
                process.executableURL = URL(fileURLWithPath: plan.wineExecutablePath)
                process.arguments = [exe, execArg]
                process.environment = plan.environment
                process.standardInput = FileHandle.nullDevice
                process.standardOutput = FileHandle.nullDevice
                process.standardError = FileHandle.nullDevice
                do {
                    try process.run()
                    print("EXEVERY_LAUNCHER_HANDOFF"); fflush(stdout)
                } catch {
                    fputs("EXEVERY_LAUNCHER_HANDOFF_FAILED \(error)\n", stderr)
                }
                return
            }
        }
        thread.start()
        return thread
    }
}
