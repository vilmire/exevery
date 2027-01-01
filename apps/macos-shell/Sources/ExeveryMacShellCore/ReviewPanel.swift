import AppKit

/// A single review surface shared by the app and local stdio helpers.
@MainActor public final class ReviewPanel: NSPanel {
    private let column = NSStackView()
    private var detailsHeight: NSLayoutConstraint?
    private let actions = NSStackView()
    private let helper: Bool
    private let contentWidth: CGFloat = 464
    private var onCancel: (() -> Void)?

    public init(symbol: String, source: String, title: String, details: String, cancel: String) {
        helper = ["--mcp","--local-api"].contains(CommandLine.arguments.dropFirst().first ?? "")
        _ = NSApplication.shared
        if helper && NSApp.activationPolicy() != .accessory { NSApp.setActivationPolicy(.accessory) }
        var mask: NSWindow.StyleMask = [.titled, .fullSizeContentView]
        if helper { mask.insert(.nonactivatingPanel) }
        super.init(contentRect:NSRect(x:0,y:0,width:512,height:300),styleMask:mask,
                   backing:.buffered,defer:false)
        appearance = ReviewStyle.appearance
        backgroundColor = ReviewStyle.surface
        animationBehavior = .none
        isReleasedWhenClosed = false
        titleVisibility = .hidden
        titlebarAppearsTransparent = true
        isMovableByWindowBackground = true
        hidesOnDeactivate = false
        collectionBehavior = [.moveToActiveSpace,.fullScreenAuxiliary]
        level = .modalPanel
        self.title = source + " · " + title
        guard let view = contentView else { return }
        column.orientation = .vertical
        column.alignment = .leading
        column.spacing = 16
        column.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(column)
        NSLayoutConstraint.activate([
            column.topAnchor.constraint(equalTo:view.topAnchor,constant:24),
            column.leadingAnchor.constraint(equalTo:view.leadingAnchor,constant:24),
            column.widthAnchor.constraint(equalToConstant:contentWidth)
        ])
        let logo = NSImageView()
        if let url = Bundle.main.url(forResource: "AppIcon", withExtension: "icns") {
            logo.image = NSImage(contentsOf: url)
        }
        logo.imageScaling = .scaleProportionallyUpOrDown
        logo.widthAnchor.constraint(equalToConstant: 32).isActive = true
        logo.heightAnchor.constraint(equalToConstant: 32).isActive = true
        let icon = NSImageView()
        icon.image = NSImage(systemSymbolName:symbol,accessibilityDescription:nil)?
            .withSymbolConfiguration(.init(pointSize:16,weight:.medium))
        icon.contentTintColor = ReviewStyle.primary
        let name = NSTextField(labelWithString:source)
        name.font = .systemFont(ofSize:14,weight:.semibold)
        name.textColor = ReviewStyle.text
        name.lineBreakMode = .byTruncatingMiddle
        name.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let header = NSStackView(views:[logo, name, NSView(), icon])
        logo.isHidden = logo.image == nil
        header.spacing = 8
        addRow(header)
        let split = title.firstIndex(where:{ $0 == "?" || $0 == "？" }).map { title.index(after:$0) } ?? title.endIndex
        let note = title[split...].trimmingCharacters(in:.whitespacesAndNewlines)
        let heading = NSTextField(wrappingLabelWithString:String(title[..<split]))
        heading.setAccessibilityLabel(heading.stringValue)
        heading.textColor = ReviewStyle.text
        heading.font = .systemFont(ofSize:18,weight:.semibold)
        heading.preferredMaxLayoutWidth = contentWidth
        addRow(heading)
        if !note.isEmpty {
            column.setCustomSpacing(6,after:heading)
            let explanation = NSTextField(wrappingLabelWithString:note)
            explanation.textColor = ReviewStyle.muted
            explanation.preferredMaxLayoutWidth = contentWidth
            addRow(explanation)
        }
        if !details.isEmpty { addDetails(details) }
        actions.orientation = .horizontal
        actions.spacing = 10
        actions.addArrangedSubview(NSView())
        if !cancel.isEmpty { _ = action(cancel,code:0) }
    }

    public func addRow(_ row:NSView) {
        row.widthAnchor.constraint(equalToConstant:contentWidth).isActive = true
        column.addArrangedSubview(row)
    }

    private func addDetails(_ details:String) {
        let text = NSTextView(frame:NSRect(x:0,y:0,width:contentWidth,height:38))
        text.isEditable = false
        text.isSelectable = true
        text.font = details.count > 100 ? .monospacedSystemFont(ofSize:12,weight:.regular) : .systemFont(ofSize:13,weight:.medium)
        text.textContainerInset = NSSize(width:9,height:11)
        text.isVerticallyResizable = true
        text.autoresizingMask = [.width]
        text.textContainer?.widthTracksTextView = true
        text.textContainer?.lineBreakMode = .byCharWrapping
        text.drawsBackground = false
        text.string = details
        text.textColor = ReviewStyle.text
        text.sizeToFit()
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.autohidesScrollers = true
        scroll.wantsLayer = true
        scroll.layer?.cornerRadius = 10
        scroll.backgroundColor = ReviewStyle.inset
        scroll.documentView = text
        detailsHeight = scroll.heightAnchor.constraint(equalToConstant:max(42,min(224,text.frame.height + 4)))
        detailsHeight?.isActive = true
        addRow(scroll)
    }

    @discardableResult public func action(_ name:String,code:Int) -> NSButton {
        let button = ReviewButton(title:name,target:self,action:#selector(choose(_:)))
        button.isBordered = false
        button.controlSize = .large
        button.tag = code
        button.widthAnchor.constraint(greaterThanOrEqualToConstant:80).isActive = true
        if code == 0 { button.keyEquivalent = "\u{1b}" }
        actions.addArrangedSubview(button)
        return button
    }
    @objc private func choose(_ button:NSButton) {
        if button.tag == 0, let onCancel { button.isEnabled = false; onCancel(); return }
        NSApp.stopModal(withCode:NSApplication.ModalResponse(rawValue:button.tag))
    }
    public override func cancelOperation(_ sender: Any?) {
        if let onCancel { onCancel() } else { NSApp.stopModal(withCode:.cancel) }
    }
    public func confirm(_ allow:String) -> Bool {
        action(allow,code:1)
        return present() == 1
    }
    private func layoutPanel() {
        contentView?.layoutSubtreeIfNeeded()
        if let detailsHeight, let frame = (screen ?? NSScreen.main)?.visibleFrame {
            let overflow = column.fittingSize.height + 64 - frame.height
            if overflow > 0 {
                detailsHeight.constant = max(42, detailsHeight.constant - overflow)
                contentView?.layoutSubtreeIfNeeded()
            }
        }
        setContentSize(NSSize(width: contentWidth + 48, height: column.fittingSize.height + 48))
        center()
    }

    /// The operation has already been approved. Do not take keyboard focus
    /// or imply that dismissing a window would cancel the installation.
    public func showProgress() {
        let bar = ReviewProgress()
        bar.setAccessibilityLabel(title)
        addRow(bar)
        layoutPanel()
        ignoresMouseEvents = true
        orderFrontRegardless()
        displayIfNeeded()
    }

    public func present(cancel:(()->Void)? = nil) -> Int {
        onCancel = cancel
        let buttons = actions.arrangedSubviews.compactMap { $0 as? NSButton }
        let required = buttons.reduce(CGFloat.zero) { $0 + $1.intrinsicContentSize.width + actions.spacing }
        if required > contentWidth {
            actions.orientation = .vertical
            actions.alignment = .leading
            for button in buttons { button.widthAnchor.constraint(equalToConstant: contentWidth).isActive = true }
            actions.arrangedSubviews.first?.isHidden = true
        }
        initialFirstResponder = buttons.first(where: { $0.tag == 0 })
        addRow(actions)
        layoutPanel()
        // Keep the calling app active between consecutive reviews. Switching
        // applications on every prompt also interrupts the user's input focus.
        if helper {
            orderFrontRegardless()
            makeKey()
        } else {
            NSApp.activate(ignoringOtherApps:true)
            makeKeyAndOrderFront(nil)
        }
        defer {
            orderOut(nil)
            onCancel = nil
        }
        return NSApp.runModal(for:self).rawValue
    }
}
