import AppKit
import Carbon.HIToolbox
import ExeveryMacShellCore
import SwiftUI

/// Offers, over a running game, to move back to a display that was reconnected. Taken with a click,
/// a key or a held controller button. It goes away by itself, and nothing moves without it.
@MainActor public final class DisplayOffer {
    public static let shared = DisplayOffer()
    nonisolated static let keyID: UInt32 = 3
    /// For a part that reads the controllers: the name of the button to hold, when there is one.
    public var padButton: () -> String? = { nil }
    /// Called with what taking it does while it is on screen, and with nil after.
    public var padTakes: ((() -> Void)?) -> Void = { _ in }
    /// Whether another part of the app already uses ⌃⌥⇧D.
    public var keyTaken: () -> Bool = { false }
    static let stays: Duration = .seconds(12)

    struct Words {
        var connected = "{name} is connected again"
        var action = "Continue there"
        var hold = "Hold {button}"
        init() {}
        init?(_ answer: Any?) {
            guard let words = answer as? [String: String], let connected = words["connected"],
                let action = words["action"], let hold = words["hold"]
            else { return nil }
            (self.connected, self.action, self.hold) = (connected, action, hold)
        }
    }

    private(set) var display: ShellDisplay?
    private var panel: NSPanel?
    private var key: EventHotKeyRef?
    private var ending: Task<Void, Never>?

    func show(_ display: ShellDisplay, _ words: Words) {
        guard let screen = ShellGameScreen.now ?? NSScreen.main else { return }
        hide()
        self.display = display
        if !keyTaken() {
            RegisterEventHotKey(
                UInt32(kVK_ANSI_D), UInt32(controlKey | optionKey | shiftKey),
                EventHotKeyID(signature: ExeveryMacShellApp.keySignature, id: Self.keyID), GetApplicationEventTarget(), 0, &key)
        }
        padTakes { [weak self] in self?.take() }
        let hint = padButton().map { words.hold.replacingOccurrences(of: "{button}", with: $0) } ?? (key == nil ? "" : "⌃⌥⇧D")
        let view = ClickThroughView(
            rootView: HStack(spacing: 12) {
                Image(systemName: "display").foregroundStyle(.white.opacity(0.8))
                Text(words.connected.replacingOccurrences(of: "{name}", with: display.name)).foregroundStyle(.white)
                Button { [weak self] in self?.take() } label: {
                    HStack(spacing: 8) {
                        Text(words.action)
                        if !hint.isEmpty { Text(hint).opacity(0.65) }
                    }.padding(.horizontal, 10).padding(.vertical, 5)
                        .background(.white.opacity(0.16), in: Capsule()).foregroundStyle(.white)
                }.buttonStyle(.plain)
            }.font(.system(size: 12, weight: .semibold)).padding(.leading, 14).padding(.trailing, 7).padding(.vertical, 7)
                .background(.black.opacity(0.88), in: Capsule()).fixedSize())
        let panel = NSPanel(contentRect: .zero, styleMask: [.borderless, .nonactivatingPanel], backing: .buffered, defer: false)
        panel.level = .statusBar
        panel.isOpaque = false
        panel.backgroundColor = .clear
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .transient]
        panel.contentView = view
        let size = view.fittingSize
        let area = screen.visibleFrame
        panel.setFrame(
            NSRect(x: area.midX - size.width / 2, y: area.maxY - size.height - 18, width: size.width, height: size.height), display: true)
        panel.orderFrontRegardless()
        self.panel = panel
        ending = Task { [weak self] in
            do { try await Task.sleep(for: Self.stays) } catch { return }
            self?.hide()
        }
    }

    public func take() {
        guard let display else { return }
        hide()
        ShellDisplays.shared.move(to: display.id)
    }

    /// The displays changed again.
    func check() {
        if let display, ShellDisplays.screen(display.id) == nil { hide() }
    }

    func hide() {
        ending?.cancel()
        panel?.orderOut(nil)
        panel = nil
        display = nil
        if let key { UnregisterEventHotKey(key) }
        key = nil
        padTakes(nil)
    }

    private final class ClickThroughView<Content: View>: NSHostingView<Content> {
        override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }
    }
}
