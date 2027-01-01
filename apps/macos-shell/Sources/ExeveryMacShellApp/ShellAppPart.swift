import AppKit
import Carbon
import ExeveryMacShellCore
import WebKit

/// What the app offers a part of it.
@MainActor public protocol ShellAppHost: AnyObject {
    /// The app's own window is in front and in use.
    var isInFront: Bool { get }
    func showWindow()
    /// The keys or titles of the parts' menu items changed.
    func rebuildMenus()
    /// Runs a function body in the page; nil until the page is there.
    func callPage(_ script: String, _ arguments: [String: Any]) async -> Any?
    /// Text beside the menu bar icon.
    func markStatusItem(_ mark: String)
    func markStatusItem(_ mark: String, symbol: String?, description: String?)
}

public extension ShellAppHost {
    func markStatusItem(_ mark: String, symbol: String?, description: String?) {
        markStatusItem(mark)
    }
}

/// A part of the app's window, menus and keys that is built outside this package; what it adds to the
/// bridge is a `ShellBridgeFeature`. Every requirement has a default that does nothing.
@MainActor public protocol ShellAppPart: AnyObject {
    var startsWithoutWindow: Bool { get }
    /// Called first, once exevery-core can be asked.
    func coreReady(_ core: ExeveryCoreProcessExecutor, dataDirectory: String)
    /// The app runs and has its window; menus and keys come next.
    func attach(to app: any ShellAppHost)
    /// The page's message handlers, its view, and the folder its files are read from.
    func configure(_ page: WKUserContentController)
    func pageMade(_ view: WKWebView)
    func pageLoads(from folder: URL)
    /// Global keys can be registered (Carbon). `hotKey` is true for one of this part.
    func keysReady()
    func hotKey(_ id: EventHotKeyID) -> Bool
    var fileMenuItems: [NSMenuItem] { get }
    var windowMenuItems: [NSMenuItem] { get }
    var statusMenuItems: [NSMenuItem] { get }
    /// A language tag such as `pt-BR`; also at the start.
    func languageChanged(to tag: String)
    /// The app was opened in the background, and then brought forward.
    func openedBehind()
    func broughtForward()
    /// The window covers a display now, and a game's end leads back to it.
    var coversScreen: Bool { get }
    /// True when it still has something to finish; `done` lets the app quit.
    func finishBeforeQuit(_ done: @escaping () -> Void) -> Bool
}

extension ShellAppPart {
    public var startsWithoutWindow: Bool { false }
    public func coreReady(_ core: ExeveryCoreProcessExecutor, dataDirectory: String) {}
    public func attach(to app: any ShellAppHost) {}
    public func configure(_ page: WKUserContentController) {}
    public func pageMade(_ view: WKWebView) {}
    public func pageLoads(from folder: URL) {}
    public func keysReady() {}
    public func hotKey(_ id: EventHotKeyID) -> Bool { false }
    public var fileMenuItems: [NSMenuItem] { [] }
    public var windowMenuItems: [NSMenuItem] { [] }
    public var statusMenuItems: [NSMenuItem] { [] }
    public func languageChanged(to tag: String) {}
    public func openedBehind() {}
    public func broughtForward() {}
    public var coversScreen: Bool { false }
    public func finishBeforeQuit(_ done: @escaping () -> Void) -> Bool { false }
}
