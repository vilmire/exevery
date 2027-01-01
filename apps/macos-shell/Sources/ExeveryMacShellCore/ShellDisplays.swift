import CoreGraphics
import Foundation
import notify
#if canImport(AppKit)
import AppKit
#endif

/// Tells the window driver which display Windows takes for its primary one. The file belongs to
/// a Windows environment: all its programs share one desktop. The driver reads it when a program
/// starts, when the notification comes and when macOS reports a change of the displays.
public enum PrimaryDisplayFile {
    public static let changed = "com.exevery.primary-display"

    /// Core names the same file in `WINE_PRIMARY_DISPLAY_FILE` (`container/primary_display.rs`).
    public static func url(prefix: String) -> URL {
        URL(fileURLWithPath: prefix).appendingPathComponent(".exevery-runtime-links/primary-display.conf")
    }

    /// False when the environment has not been made yet.
    @discardableResult
    public static func write(display id: String, prefix: String) -> Bool {
        let files = FileManager.default
        var isFolder: ObjCBool = false
        guard files.fileExists(atPath: prefix, isDirectory: &isFolder), isFolder.boolValue else { return false }
        let file = url(prefix: prefix)
        let text = Data("display=\(id)\n".utf8)
        // The same value again is also news: after a loss the driver goes back to a display only when told so.
        if (try? Data(contentsOf: file)) == text {
            announce()
            return true
        }
        do {
            try files.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            // In one step: a file beside it, renamed.
            try text.write(to: file, options: .atomic)
        } catch {
            return false
        }
        announce()
        return true
    }

    public static func announce() { notify_post(changed) }
}

/// The displays of this Mac, the player's choices about them, and what was told to the games.
public final class ShellDisplays: @unchecked Sendable {
    public static let shared = ShellDisplays()

    /// The player chose this display for now: a window that covers one goes there.
    @MainActor public var moved: ((String) -> Void)?
    /// The covered display went away for good, or its place changed.
    @MainActor public var settled: (() -> Void)?
    /// What the page shows about displays may be different now.
    @MainActor public var changed: (() -> Void)?
    /// A display that was in use is there again while something is on. Nothing moves by itself.
    @MainActor public var offered: ((ShellDisplay) -> Void)?
    @MainActor private var looking: Task<Void, Never>?

    private let lock = NSLock()
    private var file: URL?
    private var policy = ShellDisplayPolicy()
    private var presence = ShellDisplayPresence()
    /// Also those that dropped out a moment ago, after the others.
    private var displays: [ShellDisplay] = []
    /// What each environment was last told.
    private var told: [String: String] = [:]
    private var last: (prefix: String, display: String)?
    /// The display a window of ours covers, or did before it dropped out.
    private var covered: String?
    /// Displays that went away in use, and were not offered since.
    private var lost: Set<String> = []

    public init() {}

    private func locked<T>(_ body: () throws -> T) rethrows -> T {
        lock.lock()
        defer { lock.unlock() }
        return try body()
    }
    private func save() {
        guard let file, let data = try? JSONEncoder().encode(policy) else { return }
        try? data.write(to: file, options: .atomic)
    }

    // MARK: What is connected

    public func open(file: URL) {
        locked {
            self.file = file
            if let data = try? Data(contentsOf: file), let stored = try? JSONDecoder().decode(ShellDisplayPolicy.self, from: data) {
                policy = stored
            }
        }
    }

    public func update(_ now: [ShellDisplay], at date: Date = Date()) {
        locked {
            for (old, new) in policy.saw(now, at: date) {
                presence.rename(old, to: new)
                displays.removeAll { $0.id == old }
                if covered == old { covered = new }
                if lost.remove(old) != nil { lost.insert(new) }
                for (prefix, id) in told where id == old { tell(prefix, new) }
            }
            let ids = Set(now.map(\.id))
            let returned = presence.update(ids, at: date)
            let dropped = presence.dropped
            displays = now + displays.filter { dropped.contains($0.id) && !ids.contains($0.id) }
            // It was never away: the games go on there.
            if told.values.contains(where: returned.contains) { PrimaryDisplayFile.announce() }
            save()
        }
    }
    public func slept() { locked { presence.slept() } }
    public func woke(at date: Date = Date()) { locked { presence.woke(at: date) } }
    /// When to call `settle` next.
    public var next: Date? { locked { presence.next } }

    /// What went away for good is left behind: everything on it is on the Mac's display from now on.
    /// Returns a display to offer: one that was in use before it went, and is back while something is on.
    @discardableResult
    public func settle(at date: Date = Date(), running: (String) -> Bool) -> ShellDisplay? {
        let back = locked { () -> [ShellDisplay] in
            let change = presence.settle(at: date)
            let chosen = policy.chosen(among: displays)?.id
            displays.removeAll { change.gone.contains($0.id) }
            policy.settled(displays)
            lost.formUnion(change.gone.filter { id in id == covered || id == chosen || told.values.contains(id) })
            if let home = ShellDisplayPolicy.home(displays) {
                // Named, not `display=`: the main display can be another one once the lost one is back.
                for (prefix, id) in told where change.gone.contains(id) { tell(prefix, home.id) }
                if let id = covered, change.gone.contains(id) { covered = home.id }
            }
            // Once for each time it went, however often it flaps.
            let back = displays.filter { change.back.contains($0.id) && lost.contains($0.id) && !$0.isBuiltIn }
            lost.subtract(change.back)
            return back
        }
        guard let display = back.first else { return nil }
        let (covering, prefixes) = locked { (covered != nil, Array(told.keys)) }
        return covering || prefixes.contains(where: running) ? display : nil
    }

    #if canImport(AppKit)
    @MainActor public func start(dataDirectory: String) {
        open(file: URL(fileURLWithPath: dataDirectory).appendingPathComponent("displays.json"))
        update(Self.read())
        NotificationCenter.default.addObserver(
            forName: NSApplication.didChangeScreenParametersNotification, object: nil, queue: .main
        ) { _ in MainActor.assumeIsolated { ShellDisplays.shared.screensChanged() } }
        let center = NSWorkspace.shared.notificationCenter
        for name in [NSWorkspace.willSleepNotification, NSWorkspace.screensDidSleepNotification] {
            center.addObserver(forName: name, object: nil, queue: .main) { _ in ShellDisplays.shared.slept() }
        }
        for name in [NSWorkspace.didWakeNotification, NSWorkspace.screensDidWakeNotification] {
            center.addObserver(forName: name, object: nil, queue: .main) { _ in
                MainActor.assumeIsolated {
                    ShellDisplays.shared.woke()
                    ShellDisplays.shared.screensChanged()
                }
            }
        }
    }

    @MainActor private func screensChanged() {
        update(Self.read())
        // The window covers another display meanwhile, and its own again once that is back.
        settled?()
        changed?()
        look()
    }

    /// Looks again when a display that dropped out counts as gone, or a new one as there.
    @MainActor private func look() {
        looking?.cancel()
        guard let next else { return }
        looking = Task { @MainActor in
            try? await Task.sleep(for: .seconds(max(0.1, next.timeIntervalSinceNow)))
            guard !Task.isCancelled else { return }
            let offer = settle { !ShellHTTPBridge.programs(inPrefix: $0).isEmpty }
            settled?()
            changed?()
            if let offer { offered?(offer) }
            look()
        }
    }

    /// The offer was taken.
    @MainActor public func move(to id: String) {
        if handle(.move(display: id), running: { _ in false }) != nil { changed?() }
    }

    @MainActor static func read() -> [ShellDisplay] {
        var ids = [CGDirectDisplayID](repeating: 0, count: 32)
        var count: UInt32 = 0
        CGGetOnlineDisplayList(32, &ids, &count)
        // The built-in one can be the copy of a mirrored pair, which has no screen of its own.
        let mirrored = ids.prefix(Int(count)).filter { CGDisplayIsBuiltin($0) != 0 }.map(CGDisplayMirrorsDisplay)
        var seen = Set<String>()
        return NSScreen.screens.compactMap { screen in
            guard let id = screen.displayID, let uuid = identity(id), seen.insert(uuid).inserted else { return nil }
            return ShellDisplay(
                id: uuid, name: screen.localizedName, isBuiltIn: CGDisplayIsBuiltin(id) != 0 || mirrored.contains(id),
                isMain: id == CGMainDisplayID(),
                make: .init(vendor: CGDisplayVendorNumber(id), model: CGDisplayModelNumber(id), serial: CGDisplaySerialNumber(id)))
        }
    }

    @MainActor public static func screen(_ id: String) -> NSScreen? {
        NSScreen.screens.first { $0.displayID.flatMap(identity) == id }
    }
    @MainActor public static func id(of screen: NSScreen) -> String? { screen.displayID.flatMap(identity) }
    #endif

    static func identity(_ display: CGDirectDisplayID) -> String? {
        guard let uuid = CGDisplayCreateUUIDFromDisplayID(display)?.takeRetainedValue() else { return nil }
        return CFUUIDCreateString(nil, uuid) as String?
    }

    // MARK: Where to

    public func answer(game: String? = nil) -> ShellDisplayPolicy.Answer? { locked { policy.answer(game: game, among: displays) } }
    public var home: String? { locked { ShellDisplayPolicy.home(displays)?.id } }
    /// The display a window of ours covers, or goes back to when it dropped out for a moment.
    public var coveredDisplay: String? { locked { covered } }
    public func cover(_ id: String?) { locked { covered = id } }

    /// Something is started in `prefix`, its launcher open already or not. What would need a question
    /// that nobody was asked, as from a Mac shortcut, stays on the Mac's display.
    /// False when the environment has not been made yet: call again once it is.
    @discardableResult
    public func place(prefix: String, game: String?, requested: String? = nil) -> Bool {
        let done = locked {
            guard let home = ShellDisplayPolicy.home(displays) else { return true }
            var id = home.id
            if let requested, displays.contains(where: { $0.id == requested }) {
                id = requested
            } else if case .use(let display) = policy.answer(game: game, among: displays) {
                id = display.id
            }
            guard tell(prefix, id) else { return false }
            last = (prefix, id)
            return true
        }
        notifyChanged()
        return done
    }

    /// An installer or a tool: where the player chose to be for now, whatever the settings say about games.
    public func placeTool(prefix: String) {
        locked {
            guard let display = policy.chosen(among: displays) ?? ShellDisplayPolicy.home(displays) else { return }
            _ = tell(prefix, display.id)
        }
    }

    /// Call with the lock held.
    @discardableResult
    private func tell(_ prefix: String, _ id: String) -> Bool {
        guard PrimaryDisplayFile.write(display: id, prefix: prefix) else { return false }
        told[prefix] = id
        if last?.prefix == prefix { last = (prefix, id) }
        return true
    }

    /// Something was started in it since the app was opened.
    func isPlaced(_ prefix: String) -> Bool { locked { told[prefix] != nil } }
    /// Where the next game goes, as far as it is known without a question.
    var nextDisplay: String? {
        locked {
            if case .use(let display) = policy.answer(among: displays) { return display.id }
            return ShellDisplayPolicy.home(displays)?.id
        }
    }
    var count: Int { locked { displays.count } }

    // MARK: What the page asks and says

    public enum Request: Equatable {
        case question(game: String?)
        case answer(display: String, asked: [String], remember: Bool)
        case move(display: String)
        case use(display: String, ShellDisplayPolicy.Use)
        case order([String])
        case game(String, display: String?)
        case forget(display: String)
    }

    /// Nil when it names a display that is not there, or not known.
    public func handle(_ request: Request, running: (String) -> Bool) -> [String: Any]? {
        var ask: [ShellDisplay] = []
        var to: String?
        let done = locked { () -> Bool in
            switch request {
            case .question(let game):
                if case .ask(let displays) = policy.answer(game: game, among: displays) { ask = displays }
                return true
            case .answer(let display, let asked, let remember):
                guard policy.answered(display, asked: asked, remember: remember, among: displays) else { return false }
                to = policy.chosen(among: displays)?.id
            case .move(let display):
                guard policy.switched(to: display, among: displays) else { return false }
                to = policy.chosen(among: displays)?.id
                // What runs goes along.
                if let to { for prefix in told.keys { tell(prefix, to) } }
            case .use(let display, let use):
                guard policy.set(use, for: display) else { return false }
            case .order(let ids): policy.order(ids)
            case .forget(let display):
                // One that is there would only be found again.
                guard !displays.contains(where: { $0.id == display }) else { return false }
                policy.forget(display)
            case .game(let game, let display):
                guard policy.setGame(game, to: display) else { return false }
            }
            save()
            return true
        }
        guard done else { return nil }
        if let to {
            #if canImport(AppKit)
            Task { @MainActor in self.moved?(to) }
            #endif
        }
        var state = self.state(running: running)
        if !ask.isEmpty { state["ask"] = ask.map { ["id": $0.id, "name": $0.name] } }
        return state
    }

    public func state(running: (String) -> Bool) -> [String: Any] {
        // Asked outside the lock: it looks through the Mac's programs.
        let game = locked { displays.count > 1 ? last : nil }.flatMap { running($0.prefix) ? $0.display : nil }
        return locked {
            let connected = Set(displays.map(\.id))
            let home = ShellDisplayPolicy.home(displays)
            var here = policy.chosen(among: displays)?.id ?? covered ?? game
            if here == nil, case .use(let display) = policy.answer(among: displays) { here = display.id }
            return [
                "ok": true, "connected": displays.count,
                "here": here.flatMap { connected.contains($0) ? $0 : nil } ?? home?.id ?? "",
                "home": home.map { ["id": $0.id, "name": $0.name, "built_in": $0.isBuiltIn] as [String: Any] } ?? [:],
                "displays": policy.known.map { known -> [String: Any] in
                    ["id": known.id, "name": known.name, "use": known.use.rawValue, "connected": connected.contains(known.id),
                     "last_seen": known.seen.timeIntervalSince1970]
                },
                "games": policy.games,
            ]
        }
    }

    private func notifyChanged() {
        #if canImport(AppKit)
        Task { @MainActor in self.changed?() }
        #endif
    }
}

#if canImport(AppKit)
extension NSScreen {
    var displayID: CGDirectDisplayID? {
        (deviceDescription[NSDeviceDescriptionKey("NSScreenNumber")] as? NSNumber)?.uint32Value
    }
}

/// The display a game's window is on, which need not be the main one.
public enum ShellGameDisplay {
    /// The display with the middle of the largest window of `pid`.
    public static func of(pid: pid_t) -> CGDirectDisplayID? {
        ShellHTTPBridge.onScreenWindows().filter { $0.ownerPid == pid }
            .max { $0.width * $0.height < $1.width * $1.height }.flatMap(of(window:))
    }
    static func of(window: ShellHTTPBridge.OnScreenWindow) -> CGDirectDisplayID? {
        var display: CGDirectDisplayID = 0
        var count: UInt32 = 0
        let middle = CGPoint(x: window.x + window.width / 2, y: window.y + window.height / 2)
        guard CGGetDisplaysWithPoint(middle, 1, &display, &count) == .success, count > 0 else { return nil }
        return display
    }
    @MainActor public static func screen(_ display: CGDirectDisplayID) -> NSScreen? {
        NSScreen.screens.first { $0.displayID == display }
    }
    @MainActor public static func id(_ screen: NSScreen) -> CGDirectDisplayID? { screen.displayID }
}
#endif

extension ShellHTTPBridge {
    /// Where the programs in `prefix` are, or will be; the main display otherwise.
    func gameDisplay(prefix: String) -> CGDirectDisplayID {
        #if canImport(AppKit)
        // With one display there is nothing to look for.
        if displays.count > 1 {
            let prefix = URL(fileURLWithPath: prefix).standardizedFileURL.path
            if displays.isPlaced(prefix), let window = Self.windows(inPrefix: prefix, anySpace: false).first,
                let display = ShellGameDisplay.of(window: window)
            {
                return display
            }
            if let id = displays.nextDisplay, let uuid = CFUUIDCreateFromString(nil, id as CFString) {
                let display = CGDisplayGetDisplayIDFromUUID(uuid)
                if display != 0, CGDisplayIsOnline(display) != 0 { return display }
            }
        }
        #endif
        return CGMainDisplayID()
    }

    /// The name a game's own display is kept under.
    func displayGame(instanceID: String, registrationID: String?) -> String? {
        guard let folder = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else { return nil }
        if let registrationID, !registrationID.isEmpty { return "\(instanceID)/\(registrationID)" }
        let store = (try? Data(contentsOf: folder.appendingPathComponent("registrations.json"))).flatMap(jsonObject(in:))
        return "\(instanceID)/\(store?["primary_registration_id"] as? String ?? "main")"
    }

    func handleDisplays(body: Data?) -> ShellHTTPResponse {
        let running = { (prefix: String) -> Bool in
            #if canImport(AppKit)
            return !Self.programs(inPrefix: prefix).isEmpty
            #else
            return false
            #endif
        }
        guard let body else { return jsonResponse(statusCode: 200, object: displays.state(running: running)) }
        guard let request = displayRequest(jsonObject(in: body) ?? [:]) else {
            return errorResponse(statusCode: 400, code: "invalid_display_request", message: "The display request was not valid.")
        }
        guard let state = displays.handle(request, running: running) else {
            return errorResponse(statusCode: 409, code: "display_not_connected", message: "That display is not connected.")
        }
        return jsonResponse(statusCode: 200, object: state)
    }

    private func displayRequest(_ object: [String: Any]) -> ShellDisplays.Request? {
        let game = trimmedString("instance_id", in: object).flatMap {
            displayGame(instanceID: $0, registrationID: trimmedString("registration_id", in: object))
        }
        let display = trimmedString("display", in: object)
        switch object["action"] as? String {
        case "question": return .question(game: game)
        case "answer":
            return display.map {
                .answer(display: $0, asked: object["asked"] as? [String] ?? [], remember: object["remember"] as? Bool == true)
            }
        case "move": return display.map { .move(display: $0) }
        case "use":
            guard let display, let use = (object["use"] as? String).flatMap(ShellDisplayPolicy.Use.init(rawValue:)) else { return nil }
            return .use(display: display, use)
        case "forget": return display.map { .forget(display: $0) }
        case "order": return (object["order"] as? [String]).map { .order($0) }
        case "game": return game.map { .game($0, display: display == "settings" ? nil : display) }
        default: return nil
        }
    }
}
