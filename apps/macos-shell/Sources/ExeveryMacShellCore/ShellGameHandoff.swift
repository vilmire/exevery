#if canImport(AppKit)
import AppKit
import Foundation

/// Hands the front to a game Exevery started, and takes it back when the game ends.
///
/// macOS lets an app come forward only when the one in front yields to it. Without
/// that, a game's window opens behind this one or in another Space.
@MainActor public final class ShellGameHandoff {
    public static let shared = ShellGameHandoff()

    /// Called when the game the player was in has ended.
    public var returned: (() -> Void)?

    private var waiting: [String: Date] = [:]
    /// Starts under way, with the windows and programs there were. One game can be several
    /// programs, one after the other: launcher, updater, starter, the game itself.
    private var starting: [String: Start] = [:]
    private var played: (instanceID: String, prefix: String)?
    private struct Start {
        var since = Date()
        var windows: Set<Int>
        var owners: Set<pid_t>
        /// A program of the start has shown itself: the launcher's own windows no longer count.
        var began = false
        /// The programs there were, when the launcher was open already: it may take the start
        /// without a new window or program, and then its own window is where to go on.
        var asked: Set<pid_t>?
    }
    /// How long an open launcher has to show or start something by itself.
    private static let launcherWait: TimeInterval = 6
    /// Small windows since when: a splash screen comes and goes. In front, it would take
    /// a full screen of ours away for a moment and leave the Mac's desktop around it.
    private var small: [Int: Date] = [:]
    /// The app that got the front last, for as long as it keeps it.
    private var front: (pid: pid_t, prefix: String)?
    private var timer: Timer?

    private init() {}

    public func start() {
        guard timer == nil else { return }
        timer = .scheduledTimer(withTimeInterval: 0.4, repeats: true) { _ in
            MainActor.assumeIsolated { ShellGameHandoff.shared.tick() }
        }
        timer?.tolerance = 0.1
        let center = NSWorkspace.shared.notificationCenter
        center.addObserver(forName: NSWorkspace.didActivateApplicationNotification, object: nil, queue: .main) { note in
            guard let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication else { return }
            MainActor.assumeIsolated { ShellGameHandoff.shared.activated(app) }
        }
        center.addObserver(forName: NSWorkspace.didTerminateApplicationNotification, object: nil, queue: .main) { note in
            guard let app = note.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication else { return }
            let pid = app.processIdentifier
            MainActor.assumeIsolated { ShellGameHandoff.shared.ended(pid) }
        }
    }

    /// Lets `app` in front of this one. Does nothing when the player is elsewhere.
    @discardableResult
    static func yield(to app: NSRunningApplication) -> Bool {
        guard NSApp?.isActive == true else { return false }
        if #available(macOS 14.0, *) {
            NSApp.yieldActivation(to: app)
            return app.activate(from: .current, options: [])
        }
        return app.activate(options: [.activateIgnoringOtherApps])
    }

    /// "Return to game" and "Show window": the session's app with a window, as asked for by hand.
    func bringForward(prefix: String) {
        let hidden = ShellHTTPBridge.windowOwner(inPrefix: prefix, anySpace: true)
        if let pid = hidden, let app = NSRunningApplication(processIdentifier: pid) { Self.yield(to: app) }
    }

    /// A game is about to start in `prefix`. With its launcher open, no "first window" tells
    /// when to step aside: the launcher's question or the game's own window is a new one.
    nonisolated static func gameStarts(instanceID: String, prefix: String) {
        let windows = ShellHTTPBridge.windows(inPrefix: prefix, anySpace: true)
        let start = Start(
            windows: Set(windows.map(\.windowId)), owners: Set(windows.map(\.ownerPid)),
            asked: windows.isEmpty ? nil : ShellHTTPBridge.programs(inPrefix: prefix))
        Task { @MainActor in
            shared.played = (instanceID, prefix)
            guard !windows.isEmpty else { return }
            shared.waiting[prefix] = nil
            shared.starting[prefix] = start
        }
    }

    /// A game started from our full screen is over while its launcher stays open. Only when the
    /// player is still in that environment, not when they have moved on to another app.
    public func gameEnded(instanceID: String) {
        guard let played, played.instanceID == instanceID, let app = NSWorkspace.shared.frontmostApplication, !app.isEqual(NSRunningApplication.current),
            ShellHTTPBridge.processWinePrefix(pid: app.processIdentifier) == played.prefix
        else { return }
        returned?()
    }

    private func tick() {
        let now = Date()
        for prefix in ShellHTTPBridge.startingPrefixes() where waiting[prefix] == nil && starting[prefix] == nil { waiting[prefix] = now }
        guard !waiting.isEmpty || !starting.isEmpty else {
            small = [:]
            return
        }
        waiting = waiting.filter { now.timeIntervalSince($0.value) < ShellHTTPBridge.launchWindowWaitLimit }
        // A window in full screen is in a Space of its own: a game's window is never on screen beside it.
        let apart = NSApp.windows.contains { $0.styleMask.contains(.fullScreen) && $0.isVisible }
        for prefix in waiting.keys {
            guard let pid = lasting(ShellHTTPBridge.windows(inPrefix: prefix, anySpace: apart), now).first?.ownerPid,
                let app = NSRunningApplication(processIdentifier: pid), app.activationPolicy == .regular
            else { continue }
            waiting[prefix] = nil
            // The page notes the first window otherwise, but it sleeps while a game covers it. A launch
            // still marked as starting would hand the front over again on coming back to Exevery.
            ShellHTTPBridge.clearPendingLaunch(prefixPath: prefix)
            let windows = ShellHTTPBridge.windows(inPrefix: prefix, anySpace: true)
            starting[prefix] = Start(windows: Set(windows.map(\.windowId)), owners: Set(windows.map(\.ownerPid)).union([pid]))
            if app.isActive { activated(app) } else { Self.yield(to: app) }
        }
        starting = starting.filter { now.timeIntervalSince($0.value.since) < ShellHTTPBridge.launchWindowWaitLimit }
        for (prefix, start) in starting {
            let all = ShellHTTPBridge.windows(inPrefix: prefix, anySpace: apart).filter { !start.windows.contains($0.windowId) }
            if let asked = start.asked, !all.isEmpty || now.timeIntervalSince(start.since) >= Self.launcherWait {
                starting[prefix]?.asked = nil
                if all.isEmpty, ShellHTTPBridge.programs(inPrefix: prefix).isSubset(of: asked) { bringForward(prefix: prefix) }
            }
            let new = lasting(all, now)
            // The next program's window first; the launcher may ask something only before that.
            guard let window = new.first(where: { !start.owners.contains($0.ownerPid) }) ?? (start.began ? nil : new.first),
                let app = NSRunningApplication(processIdentifier: window.ownerPid), app.activationPolicy == .regular
            else { continue }
            starting[prefix]?.windows.formUnion(new.map(\.windowId))
            if starting[prefix]?.owners.insert(window.ownerPid).inserted == true {
                starting[prefix]?.began = true
                starting[prefix]?.since = now
            }
            if app.isActive { activated(app) } else { Self.yield(to: app) }
        }
    }

    /// Those of a usual size, and the smaller ones that stay.
    private func lasting(_ windows: [ShellHTTPBridge.OnScreenWindow], _ now: Date) -> [ShellHTTPBridge.OnScreenWindow] {
        windows.filter { window in
            guard Self.isSmall(width: window.width, height: window.height) else { return true }
            let since = small[window.windowId] ?? now
            small[window.windowId] = since
            return now.timeIntervalSince(since) >= 4
        }
    }
    nonisolated static func isSmall(width: Int, height: Int) -> Bool { width < 480 && height < 360 }

    private func activated(_ app: NSRunningApplication) {
        let pid = app.processIdentifier
        front = ShellHTTPBridge.processWinePrefix(pid: pid).map { (pid, $0) }
    }

    private func ended(_ pid: pid_t) {
        guard let last = front, last.pid == pid else { return }
        front = nil
        // A launcher, or the game proper after its starter, takes over within a moment.
        Task { @MainActor in
            // Between two programs of one start there may be no window for some seconds.
            let ticks = starting[last.prefix] == nil ? 1 : 6
            for _ in 0..<ticks {
                try? await Task.sleep(for: .milliseconds(700))
                guard front == nil, ShellHTTPBridge.windowOwner(inPrefix: last.prefix, anySpace: false) == nil else { return }
            }
            guard front == nil, waiting[last.prefix] == nil,
                ShellHTTPBridge.windowOwner(inPrefix: last.prefix, anySpace: false) == nil
            else { return }
            returned?()
        }
    }
}

extension ShellHTTPBridge {
    /// Prefixes with a launch of this shell that has no window yet.
    static func startingPrefixes() -> [String] {
        hostMetalSyncLock.lock()
        defer { hostMetalSyncLock.unlock() }
        return Array(launchStartedAtByPrefix.keys)
    }

    /// Every program running in `prefix`.
    static func programs(inPrefix prefix: String) -> Set<pid_t> {
        var pids = [pid_t](repeating: 0, count: Int(proc_listallpids(nil, 0)) + 64)
        let count = Int(proc_listallpids(&pids, Int32(pids.count * MemoryLayout<pid_t>.stride)))
        return Set(pids.prefix(max(0, count)).filter { $0 > 0 && processWinePrefix(pid: $0) == prefix })
    }

    /// The process in `prefix` that owns its frontmost real window. `anySpace` also
    /// counts one that is not on the Space being shown.
    static func windowOwner(inPrefix prefix: String, anySpace: Bool) -> pid_t? {
        windows(inPrefix: prefix, anySpace: anySpace).first?.ownerPid
    }

    /// The real windows of the programs in `prefix`, front to back.
    static func windows(inPrefix prefix: String, anySpace: Bool) -> [OnScreenWindow] {
        let options: CGWindowListOption = anySpace ? [.optionAll, .excludeDesktopElements] : [.optionOnScreenOnly, .excludeDesktopElements]
        var owned: [pid_t: Bool] = [:]
        return realWindows(options).filter { window in
            // AppKit keeps a hidden 500 x 500 window in every app.
            guard window.ownerPid > 0, !(anySpace && window.width == 500 && window.height == 500) else { return false }
            let own = owned[window.ownerPid] ?? (processWinePrefix(pid: window.ownerPid) == prefix)
            owned[window.ownerPid] = own
            return own
        }
    }
}
#endif
