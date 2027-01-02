import AppKit
import ExeveryMacShellCore
import WebKit

@MainActor
final class WebViewHostViewController: NSViewController, WKNavigationDelegate, WKUIDelegate {
    /// Native status page currently rendered in place of the web UI, if any.
    private enum StatusPageKind {
        case bundleUnavailable(ShellWebLoadDiagnostics)
        case loadFailed(ShellWebNavigationFailureCategory)
        case launchRejected
    }

    /// Upper bound on how long the native launch overlay may cover the window if
    /// WebKit never reports a finished or failed navigation.
    private static let launchOverlayTimeout: Duration = .seconds(20)

    private let loadTarget: WebUILoadTarget
    private let bridgeConfig: BridgeSecurityConfig
    private let bridgeLaunchConfig: WebUIBridgeLaunchConfig?
    private let bridge: MockShellBridge
    private let parts: [any ShellAppPart]
    private let webContentLogger: ShellWebContentLogger
    private let dataProfile: ShellDataProfile
    private var webView: WKWebView?
    private var bridgeHandler: LocalBridgeMessageHandler?
    private var launchOverlay: ShellLaunchOverlayView?
    private var statusPage: StatusPageKind?
    private var hasLoadedWebUI = false
    var onLocaleChange: ((ShellLocale) -> Void)?

    init(
        loadTarget: WebUILoadTarget,
        bridgeConfig: BridgeSecurityConfig,
        bridgeLaunchConfig: WebUIBridgeLaunchConfig? = nil,
        bridge: MockShellBridge = MockShellBridge(),
        parts: [any ShellAppPart] = [],
        webContentLogger: ShellWebContentLogger = NSLogShellWebContentLogger(),
        dataProfile: ShellDataProfile = ShellDataProfile.resolve()
    ) {
        self.loadTarget = loadTarget
        self.bridgeConfig = bridgeConfig
        self.bridgeLaunchConfig = bridgeLaunchConfig
        self.bridge = bridge
        self.parts = parts
        self.webContentLogger = webContentLogger
        self.dataProfile = dataProfile
        super.init(nibName: nil, bundle: nil)
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    /// Runs a function body in the page; nil until the page is there, or when it failed.
    func callPage(_ script: String, _ arguments: [String: Any]) async -> Any? {
        guard let webView, hasLoadedWebUI else { return nil }
        return await withCheckedContinuation { result in
            webView.callAsyncJavaScript(script, arguments: arguments, in: nil, in: .page) { reply in
                nonisolated(unsafe) let value = try? reply.get()
                result.resume(returning: value)
            }
        }
    }

    func setWebLocale(_ locale: ShellLocale) {
        let escaped = Self.javascriptEscaped(locale.rawValue)
        let js = """
        (function() {
          try {
            localStorage.setItem('exevery_locale', '\(escaped)');
            localStorage.setItem('exevery_ui_locale', '\(escaped)');
            if (typeof window.__exeverySetLocale === 'function') {
              window.__exeverySetLocale('\(escaped)');
            }
          } catch (e) {}
        })();
        """
        webView?.evaluateJavaScript(js, completionHandler: nil)
        // Native status pages are rendered by the shell, so re-render them in the new language.
        if let statusPage {
            showStatusPage(statusPage)
        }
    }

    /// The page's Help.
    func showHelp() {
        guard let webView, hasLoadedWebUI else { return }
        webView.evaluateJavaScript("window.__exeveryHelp?.()", completionHandler: nil)
    }
    /// Offers to go on there: on the page, or over the game in the page's words.
    func offerDisplay(_ display: ShellDisplay, overGame: Bool) {
        guard hasLoadedWebUI, let webView else {
            if overGame { DisplayOffer.shared.show(display, .init()) }
            return
        }
        webView.callAsyncJavaScript(
            "return window.__exeveryDisplayOffer?.(id, name, overGame)",
            arguments: ["id": display.id, "name": display.name, "overGame": overGame], in: nil, in: .page
        ) { result in
            guard overGame else { return }
            DisplayOffer.shared.show(display, DisplayOffer.Words(try? result.get()) ?? .init())
        }
    }
    /// What the page shows about the displays may be different now.
    func displaysChanged() {
        guard hasLoadedWebUI else { return }
        webView?.evaluateJavaScript("window.__exeveryDisplays?.()", completionHandler: nil)
    }

    override func loadView() {
        let configuration = WKWebViewConfiguration()
        switch ShellWebKitDataStorePolicy.resolution(for: dataProfile).makeWebsiteDataStore() {
        case .success(let store):
            configuration.websiteDataStore = store
        case .failure(let error):
            configuration.websiteDataStore = .nonPersistent()
            NSLog("EXEVERY_WEBKIT_PROFILE_ISOLATION_FAILED %@", error.userMessage)
        }
        ShellWebViewConfigurationPolicy.applyBundledFileLoadPreferences(to: configuration, for: loadTarget)
        let userContentController = WKUserContentController()
        let handler = LocalBridgeMessageHandler(config: bridgeConfig, bridge: bridge)
        bridgeHandler = handler
        userContentController.add(handler, name: bridgeConfig.handlerName.rawValue)
        userContentController.addUserScript(bridgeBootstrapScript(config: bridgeConfig))
        // Mirror the page's `console.*` calls into the OS log.
        let consoleHandler = ShellWebConsoleMessageHandler(token: bridgeLaunchConfig?.token)
        userContentController.add(consoleHandler, name: "exeveryConsole")
        userContentController.addUserScript(Self.consoleBridgeScript())
        let localeHandler = ShellWebLocaleMessageHandler { [weak self] locale in
            self?.onLocaleChange?(locale)
        }
        userContentController.add(localeHandler, name: "exeveryLocale")
        userContentController.add(ShellWebAppearanceHandler(), name: "exeveryAppearance")
        let windowDragHandler = ShellWebWindowDragMessageHandler()
        userContentController.add(windowDragHandler, name: "exeveryWindowDrag")
        userContentController.addUserScript(Self.windowDragHitTestScript())
        let shellActionHandler = ShellWebActionMessageHandler { [weak self] action in
            self?.handleShellAction(action)
        }
        userContentController.add(shellActionHandler, name: ShellStatusPageRenderer.actionHandlerName)
        let activateHandler = ShellWebActivateMessageHandler()
        userContentController.add(activateHandler, name: "exeveryActivate")
        userContentController.add(ShellWebDockProgressMessageHandler(), name: ShellDockProgress.handlerName)
        let provider = parts.compactMap { $0 as? any ShellPermissionProvider }.first
        userContentController.addScriptMessageHandler(ShellPermissionsMessageHandler(provider: provider),
                                                       contentWorld: .page, name: "exeveryPermissions")
        parts.forEach { $0.configure(userContentController) }
        configuration.userContentController = userContentController

        let container = NSView(frame: .zero)
        let view = ShellFileDropWebView(frame: container.bounds, configuration: configuration)
        windowDragHandler.webView = view
        activateHandler.webView = view
        parts.forEach { $0.pageMade(view) }
        view.allowsBackForwardNavigationGestures = false
        view.navigationDelegate = self
        view.uiDelegate = self
        // Let the window's canvas show through until the first paint, so there is no
        // white flash, and keep overscroll in the same colour.
        view.setValue(false, forKey: "drawsBackground")
        view.underPageBackgroundColor = ShellAppearance.windowBackgroundColor
        ShellWebViewLayout.installFillingSubview(view, in: container)

        let strings = ShellLocalization.strings()
        let overlay = ShellLaunchOverlayView(
            productName: ShellBranding.productName,
            caption: strings.launchLoadingCaption,
            icon: NSApplication.shared.applicationIconImage
        )
        ShellWebViewLayout.installFillingSubview(overlay, in: container)
        launchOverlay = overlay

        self.webView = view
        self.view = container
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        loadWebUI()
        Task { @MainActor [weak self] in
            try? await Task.sleep(for: Self.launchOverlayTimeout)
            self?.dismissLaunchOverlay()
        }
    }

    private func dismissLaunchOverlay() {
        launchOverlay?.dismiss()
        launchOverlay = nil
    }

    private func handleShellAction(_ action: String) {
        // Retry only works while a native status page is on screen, so the live web
        // UI can never cause a reload through this channel.
        guard action == ShellStatusPageRenderer.retryAction, statusPage != nil else {
            return
        }
        statusPage = nil
        performLoadWebUI()
    }

    private func loadWebUI() {
        if case .failure(let error) = ShellWebKitDataStorePolicy.resolution(for: dataProfile).makeWebsiteDataStore() {
            showWebKitIsolationFailure(error)
            return
        }
        performLoadWebUI()
    }

    private func showWebKitIsolationFailure(_ error: ShellWebKitDataStoreError) {
        dismissLaunchOverlay()
        let brand = ShellBranding.productName
        let strings = ShellLocalization.strings()
        let html = ShellStatusPageRenderer.html(for: ShellStatusPage(
            documentTitle: "\(brand) WebKit Profile Error",
            brandName: brand,
            title: strings.webUILaunchRejectedTitle,
            message: error.userMessage,
            reasonCode: "webkit_profile_isolation_unavailable",
            tone: .error,
            languageTag: ShellLocalization.current.rawValue
        ))
        webView?.loadHTMLString(html, baseURL: nil)
        statusPage = .launchRejected
    }

    private func performLoadWebUI() {
        guard let webView else {
            return
        }

        do {
            let request = try loadTarget.request(bridgeLaunchConfig: bridgeLaunchConfig)
            switch loadTarget {
            case .devServer:
                webContentLogger.record(ShellWebContentEvent(state: .devServerRequested, reason: .devServer))
                webView.load(URLRequest(url: request.url, cachePolicy: .reloadIgnoringLocalCacheData))
            case .bundledFile(let url):
                let source = ShellWebContentSource(indexURL: url)
                let diagnostics = request.diagnostics ?? ShellWebContentLocator.diagnostics(for: source)
                let event = ShellWebContentEvent.bundledReadiness(diagnostics)
                webContentLogger.record(event)
                if diagnostics.isReadyForBundledFileLoad {
                    parts.forEach { $0.pageLoads(from: request.url.deletingLastPathComponent()) }
                    webView.loadFileURL(request.url, allowingReadAccessTo: request.readAccessURL ?? source.readAccessRootURL)
                } else {
                    showStatusPage(.bundleUnavailable(diagnostics))
                }
            }
        } catch {
            webContentLogger.record(ShellWebContentEvent(state: .loadRequestRejected, reason: .invalidLoadRequest, fallbackHTMLUsed: true))
            showStatusPage(.launchRejected)
        }
    }

    private func showStatusPage(_ kind: StatusPageKind) {
        statusPage = kind
        let html: String
        switch kind {
        case .bundleUnavailable(let diagnostics):
            html = Self.bundledWebContentFallbackHTML(diagnostics: diagnostics)
        case .loadFailed(let category):
            html = Self.navigationFailedHTML(category: category)
        case .launchRejected:
            html = Self.invalidLoadRequestHTML()
        }
        webView?.loadHTMLString(html, baseURL: nil)
    }

    // MARK: WKUIDelegate

    func webView(
        _ webView: WKWebView,
        createWebViewWith configuration: WKWebViewConfiguration,
        for navigationAction: WKNavigationAction,
        windowFeatures: WKWindowFeatures
    ) -> WKWebView? {
        guard navigationAction.targetFrame == nil,
              navigationAction.navigationType == .linkActivated,
              navigationAction.sourceFrame.isMainFrame,
              let url = navigationAction.request.url,
              url.scheme?.lowercased() == "https",
              url.host != nil,
              url.user == nil, url.password == nil else { return nil }
        NSWorkspace.shared.open(url)
        return nil
    }

    // Without these methods WKWebView drops `alert()`, `confirm()` and `prompt()`, and
    // `confirm()` answers false. They open as sheets on the window, or as an app-modal
    // alert when the window is not on screen.
    func webView(
        _ webView: WKWebView,
        runJavaScriptAlertPanelWithMessage message: String,
        initiatedByFrame frame: WKFrameInfo,
        completionHandler: @escaping @MainActor @Sendable () -> Void
    ) {
        let strings = ShellLocalization.strings()
        let alert = Self.makeAlert(message: message)
        alert.addButton(withTitle: strings.okButton)
        presentAlert(alert) { _ in
            completionHandler()
        }
    }

    func webView(
        _ webView: WKWebView,
        runJavaScriptConfirmPanelWithMessage message: String,
        initiatedByFrame frame: WKFrameInfo,
        completionHandler: @escaping @MainActor @Sendable (Bool) -> Void
    ) {
        let strings = ShellLocalization.strings()
        let alert = Self.makeAlert(message: message)
        alert.addButton(withTitle: strings.okButton)
        Self.addCancelButton(to: alert, title: strings.cancelButton)
        presentAlert(alert) { response in
            completionHandler(response == .alertFirstButtonReturn)
        }
    }

    func webView(
        _ webView: WKWebView,
        runJavaScriptTextInputPanelWithPrompt prompt: String,
        defaultText: String?,
        initiatedByFrame frame: WKFrameInfo,
        completionHandler: @escaping @MainActor @Sendable (String?) -> Void
    ) {
        let strings = ShellLocalization.strings()
        let alert = Self.makeAlert(message: prompt)
        alert.addButton(withTitle: strings.okButton)
        Self.addCancelButton(to: alert, title: strings.cancelButton)
        let textField = NSTextField(frame: NSRect(x: 0, y: 0, width: 300, height: 24))
        textField.stringValue = defaultText ?? ""
        textField.bezelStyle = .roundedBezel
        textField.font = .systemFont(ofSize: NSFont.systemFontSize)
        textField.lineBreakMode = .byTruncatingTail
        textField.usesSingleLineMode = true
        alert.accessoryView = textField
        alert.layout()
        alert.window.initialFirstResponder = textField
        presentAlert(alert) { response in
            completionHandler(response == .alertFirstButtonReturn ? textField.stringValue : nil)
        }
    }

    private static func makeAlert(message: String) -> NSAlert {
        let alert = NSAlert()
        alert.alertStyle = .informational
        alert.messageText = ShellBranding.productName
        alert.informativeText = message
        return alert
    }

    /// Adds a cancel button that answers to Escape in every language; AppKit binds Escape
    /// only to a button titled "Cancel".
    private static func addCancelButton(to alert: NSAlert, title: String) {
        let cancel = alert.addButton(withTitle: title)
        cancel.keyEquivalent = "\u{1b}"
    }

    private func presentAlert(_ alert: NSAlert, completion: @escaping (NSApplication.ModalResponse) -> Void) {
        if let window = view.window, window.isVisible, !window.isMiniaturized, window.attachedSheet == nil {
            alert.beginSheetModal(for: window) { response in
                completion(response)
            }
        } else {
            completion(alert.runModal())
        }
    }

    nonisolated func webView(_ webView: WKWebView, didFinish navigation: WKNavigation!) {
        Task { @MainActor in
            self.webContentLogger.record(
                ShellWebContentEvent(state: .navigationFinished, reason: .webKitNavigationFinished)
            )
            if self.statusPage == nil {
                self.hasLoadedWebUI = true
            }
            self.dismissLaunchOverlay()
            // Whether the page found the real bridge or runs on its in-memory mock.
            let bridge = (try? await webView.evaluateJavaScript("!!window.__EXEVERY_SHELL_BRIDGE__")) as? Bool ?? false
            NSLog("EXEVERY_SHELL_BRIDGE_DIAG page=%@ bridge=%d", ShellWebLog.address(webView.url), bridge ? 1 : 0)
        }
    }

    nonisolated func webView(_ webView: WKWebView, didFail navigation: WKNavigation!, withError error: Error) {
        Task { @MainActor in
            self.webContentLogger.record(ShellWebContentEvent.navigationFailure(error))
        }
    }

    nonisolated func webView(_ webView: WKWebView, didFailProvisionalNavigation navigation: WKNavigation!, withError error: Error) {
        Task { @MainActor in
            let event = ShellWebContentEvent.navigationFailure(error)
            self.webContentLogger.record(event)
            // If the web UI never came up (dev server down, bundle unreadable), show a native
            // status page with a retry. Cancelled navigations and failures after the web UI has
            // loaded once are ignored.
            guard !self.hasLoadedWebUI, self.statusPage == nil,
                  let category = event.navigationFailureCategory
            else {
                return
            }
            switch category {
            case .network, .fileAccess, .timeout:
                self.showStatusPage(.loadFailed(category))
            case .cancelled:
                // A superseding navigation is already in flight; keep the overlay up.
                break
            case .policy, .unknown:
                self.dismissLaunchOverlay()
            }
        }
    }

    private static func consoleBridgeScript() -> WKUserScript {
        let source = """
        (function() {
          var levels = ['log', 'info', 'warn', 'error', 'debug'];
          levels.forEach(function(level) {
            var original = console[level];
            console[level] = function() {
              try {
                var args = Array.prototype.slice.call(arguments).map(function(a) {
                  if (typeof a === 'string') return a;
                  try { return JSON.stringify(a); } catch (e) { return String(a); }
                });
                window.webkit.messageHandlers.exeveryConsole.postMessage({ level: level, args: args });
              } catch (e) {}
              if (original) original.apply(console, arguments);
            };
          });
        })();
        """
        return WKUserScript(source: source, injectionTime: .atDocumentStart, forMainFrameOnly: false)
    }

    private static func windowDragHitTestScript() -> WKUserScript {
        let source = """
        (function() {
          var interactiveSelector = 'button, input, select, textarea, a, label, summary, [role="button"], [data-no-window-drag], .page-header-actions, .library-filter-bar';
          var lastInteractive = false;
          function report(e) {
            try {
              var t = e && e.target && typeof e.target.closest === 'function' ? e.target : null;
              var isInteractive = !!(t && t.closest(interactiveSelector));
              if (isInteractive !== lastInteractive || (e && e.type === 'pointerdown')) {
                lastInteractive = isInteractive;
                if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.exeveryWindowDrag) {
                  window.webkit.messageHandlers.exeveryWindowDrag.postMessage({ interactive: isInteractive });
                }
              }
            } catch (_) {}
          }
          window.addEventListener('pointermove', report, { capture: true, passive: true });
          window.addEventListener('pointerdown', report, { capture: true, passive: true });
          window.addEventListener('mouseover', report, { capture: true, passive: true });
          // A click can arrive before any move, so the controls in the bar
          // also report their rectangles, tested before a drag begins.
          var lastRects = '';
          function reportRects() {
            try {
              var rects = [];
              var els = document.querySelectorAll(interactiveSelector);
              for (var i = 0; i < els.length; i++) {
                var r = els[i].getBoundingClientRect();
                if (r.width > 0 && r.height > 0 && r.top < 64) {
                  rects.push([r.left, r.top, r.width, r.height, els[i].matches('.sidebar-nav button[data-nav]') ? 1 : 0]);
                }
              }
              var key = JSON.stringify(rects);
              if (key !== lastRects) {
                lastRects = key;
                if (window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.exeveryWindowDrag) {
                  window.webkit.messageHandlers.exeveryWindowDrag.postMessage({ interactiveRects: rects });
                }
              }
            } catch (_) {}
          }
          var pending = false;
          function scheduleRects() {
            if (pending) return;
            pending = true;
            requestAnimationFrame(function() { pending = false; reportRects(); });
          }
          window.addEventListener('resize', scheduleRects, { passive: true });
          document.addEventListener('DOMContentLoaded', function() {
            scheduleRects();
            new MutationObserver(scheduleRects).observe(document.documentElement, { childList: true, subtree: true, attributes: true });
          });
        })();
        """
        return WKUserScript(source: source, injectionTime: .atDocumentStart, forMainFrameOnly: true)
    }

    private func bridgeBootstrapScript(config: BridgeSecurityConfig) -> WKUserScript {
        let source = """
        window.__EXEVERY_BRAND_NAME__ = '\(Self.javascriptEscaped(ShellBranding.productName))';
        window.__EXEVERY_SHELL_BRIDGE__ = {
          handlerName: '\(Self.javascriptEscaped(config.handlerName.rawValue))',
          token: '\(Self.javascriptEscaped(config.token.rawValue))',
          mode: 'stub'
        };
        """
        return WKUserScript(source: source, injectionTime: .atDocumentStart, forMainFrameOnly: true)
    }

    private static func javascriptEscaped(_ value: String) -> String {
        value
            .replacingOccurrences(of: "\\", with: "\\\\")
            .replacingOccurrences(of: "'", with: "\\'")
            .replacingOccurrences(of: "\n", with: "\\n")
    }

    private static func bundledWebContentFallbackHTML(diagnostics: ShellWebLoadDiagnostics) -> String {
        let brand = ShellBranding.productName
        let strings = ShellLocalization.strings()
        return ShellStatusPageRenderer.html(for: ShellStatusPage(
            documentTitle: "\(brand) Web UI Missing",
            brandName: brand,
            title: strings.webUIUnavailableTitle,
            message: strings.webUIUnavailableMessage,
            reasonCode: diagnostics.safeUserFacingReason,
            developerHints: [
                "cd apps/web-ui && pnpm build",
                "EXEVERY_WEB_UI_DEV_SERVER=<dev-server-url>"
            ],
            retryLabel: strings.retryButton,
            tone: .warning,
            languageTag: ShellLocalization.current.rawValue
        ))
    }

    private static func navigationFailedHTML(category: ShellWebNavigationFailureCategory) -> String {
        let brand = ShellBranding.productName
        let strings = ShellLocalization.strings()
        return ShellStatusPageRenderer.html(for: ShellStatusPage(
            documentTitle: "\(brand) Web UI Load Error",
            brandName: brand,
            title: strings.webUILoadFailedTitle,
            message: strings.webUILoadFailedMessage,
            reasonCode: "nav_failure=\(category.rawValue)",
            retryLabel: strings.retryButton,
            tone: .error,
            languageTag: ShellLocalization.current.rawValue
        ))
    }

    private static func invalidLoadRequestHTML() -> String {
        let brand = ShellBranding.productName
        let strings = ShellLocalization.strings()
        return ShellStatusPageRenderer.html(for: ShellStatusPage(
            documentTitle: "\(brand) Web UI Load Error",
            brandName: brand,
            title: strings.webUILaunchRejectedTitle,
            message: strings.webUILaunchRejectedMessage,
            reasonCode: ShellWebContentEventReason.invalidLoadRequest.rawValue,
            tone: .error,
            languageTag: ShellLocalization.current.rawValue
        ))
    }
}

/// Accepts files dragged from Finder. WKWebView treats a dropped file as a
/// navigation or ignores it, so the page's own `drop` event has no usable path.
/// This class reads the path and sends it to the page as a `exevery:file-drop`
/// event; `dragover` and `drop` still fire for the visual feedback.
final class ShellFileDropWebView: WKWebView {
    var isPointerOverInteractiveHeaderElement: Bool = false
    /// Controls inside the drag strip, in web-view points from the top-left.
    var interactiveHeaderRects: [CGRect] = []
    var navigationRects: [CGRect] = []

    // A click returning from another app may change pages, never open or quit a program.
    override func acceptsFirstMouse(for event: NSEvent?) -> Bool {
        guard let event, event.type == .leftMouseDown else { return false }
        let pt = convert(event.locationInWindow, from: nil)
        let point = CGPoint(x: pt.x, y: isFlipped ? pt.y : bounds.height - pt.y)
        return navigationRects.contains { $0.contains(point) }
    }

    override init(frame frameRect: NSRect, configuration: WKWebViewConfiguration) {
        super.init(frame: frameRect, configuration: configuration)
        registerForDraggedTypes([.fileURL])
    }

    @available(*, unavailable)
    required init?(coder: NSCoder) {
        fatalError("init(coder:) is not supported")
    }

    override func mouseDown(with event: NSEvent) {
        let pt = convert(event.locationInWindow, from: nil)
        let yFromTop = isFlipped ? pt.y : (bounds.height - pt.y)
        if ShellWindowDragRegionPolicy.shouldPerformWindowDrag(
            x: pt.x,
            yFromTop: yFromTop,
            windowWidth: bounds.width,
            isInteractiveElementHit: isPointerOverInteractiveHeaderElement
                || interactiveHeaderRects.contains { $0.contains(CGPoint(x: pt.x, y: yFromTop)) }
        ) {
            window?.performDrag(with: event)
            return
        }
        super.mouseDown(with: event)
    }

    override func draggingEntered(_ sender: any NSDraggingInfo) -> NSDragOperation {
        if sender.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) {
            evaluateJavaScript("window.dispatchEvent(new CustomEvent('exevery:file-drag-enter'));", completionHandler: nil)
            return .copy
        }
        return super.draggingEntered(sender)
    }

    override func draggingExited(_ sender: (any NSDraggingInfo)?) {
        evaluateJavaScript("window.dispatchEvent(new CustomEvent('exevery:file-drag-leave'));", completionHandler: nil)
        super.draggingExited(sender)
    }

    override func draggingEnded(_ sender: any NSDraggingInfo) {
        evaluateJavaScript("window.dispatchEvent(new CustomEvent('exevery:file-drag-leave'));", completionHandler: nil)
        // No super call: draggingEnded is optional in NSDraggingDestination and
        // WKWebView does not implement it, so forwarding it raises
        // "unrecognized selector".
    }

    override func draggingUpdated(_ sender: any NSDraggingInfo) -> NSDragOperation {
        if sender.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) {
            return .copy
        }
        return super.draggingUpdated(sender)
    }

    override func prepareForDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        if sender.draggingPasteboard.canReadObject(forClasses: [NSURL.self], options: [.urlReadingFileURLsOnly: true]) {
            return true
        }
        return super.prepareForDragOperation(sender)
    }

    override func performDragOperation(_ sender: any NSDraggingInfo) -> Bool {
        evaluateJavaScript("window.dispatchEvent(new CustomEvent('exevery:file-drag-leave'));", completionHandler: nil)
        guard let urls = sender.draggingPasteboard.readObjects(
            forClasses: [NSURL.self],
            options: [.urlReadingFileURLsOnly: true]
        ) as? [URL], let first = urls.first
        else {
            return super.performDragOperation(sender)
        }
        let viewPoint = convert(sender.draggingLocation, from: nil)
        let cssX = viewPoint.x
        let cssY = bounds.height - viewPoint.y
        NSLog("EXEVERY_SHELL_FILE_DROP path=%@ cssX=%f cssY=%f", first.path, cssX, cssY)
        // JSON-encoded, so nothing in a file name (quotes, newlines, U+2028) can
        // end the string literal and run as script.
        let detail: [String: Any] = [
            "path": first.path,
            "x": cssX,
            "y": cssY
        ]
        guard let detailData = try? JSONSerialization.data(
            withJSONObject: detail,
            options: [.withoutEscapingSlashes]
        ),
              let detailJSON = String(data: detailData, encoding: .utf8)
        else {
            return false
        }
        let script = """
        (function() {
          var detail = \(detailJSON);
          console.log('[exevery] file-drop', detail.path);
          var ev = new CustomEvent('exevery:file-drop', { detail: detail });
          window.dispatchEvent(ev);
        })();
        """
        evaluateJavaScript(script, completionHandler: nil)
        return true
    }
}

/// Writes the page's console messages to the log as `EXEVERY_WEB_CONSOLE` lines.
final class ShellWebConsoleMessageHandler: NSObject, WKScriptMessageHandler {
    private let token: BridgeToken?

    init(token: BridgeToken?) { self.token = token }

    nonisolated func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        Task { @MainActor in
            guard let body = message.body as? [String: Any] else { return }
            let level = (body["level"] as? String) ?? "log"
            let args = (body["args"] as? [String]) ?? []
            NSLog("EXEVERY_WEB_CONSOLE [%@] %@", level, ShellWebLog.text(args.joined(separator: " "), without: self.token))
        }
    }
}

final class ShellWebWindowDragMessageHandler: NSObject, WKScriptMessageHandler {
    weak var webView: ShellFileDropWebView?

    nonisolated func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        Task { @MainActor in
            guard let body = message.body as? [String: Any] else { return }
            if let rects = body["interactiveRects"] as? [[Double]] {
                self.webView?.interactiveHeaderRects = rects.compactMap { r in
                    r.count == 5 ? CGRect(x: r[0], y: r[1], width: r[2], height: r[3]) : nil
                }
                self.webView?.navigationRects = rects.compactMap { r in
                    r.count == 5 && r[4] == 1 ? CGRect(x: r[0], y: r[1], width: r[2], height: r[3]) : nil
                }
                return
            }
            guard let interactive = body["interactive"] as? Bool else { return }
            self.webView?.isPointerOverInteractiveHeaderElement = interactive
        }
    }
}

/// Brings the window forward when the page shows something that needs the user
/// and would otherwise open behind a game or launcher.
final class ShellWebActivateMessageHandler: NSObject, WKScriptMessageHandler {
    weak var webView: WKWebView?

    nonisolated func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        Task { @MainActor in
            guard let window = self.webView?.window else { return }
            if window.isMiniaturized { window.deminiaturize(nil) }
            window.makeKeyAndOrderFront(nil)
            window.orderFrontRegardless()
            if #available(macOS 14.0, *) {
                NSApp.activate()
            } else {
                NSApp.activate(ignoringOtherApps: true)
            }
        }
    }
}

/// Shows the page's launch or install progress on the Dock icon
/// (`ShellDockProgress`). One presenter for the app: the Dock tile is the app's.
final class ShellWebDockProgressMessageHandler: NSObject, WKScriptMessageHandler {
    @MainActor private static var presenter: ShellDockProgressPresenter?

    nonisolated func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        Task { @MainActor in
            let percent = ShellDockProgress.percent(fromMessageBody: message.body)
            let presenter = Self.presenter ?? ShellDockProgressPresenter()
            Self.presenter = presenter
            presenter.show(percent)
        }
    }
}

/// Brings Exevery to the front. macOS may refuse an app that asks for itself without a click
/// or a key, as after a controller button; opening the app again is not refused.
@MainActor public enum ShellFront {
    public static func bring() async {
        guard !NSApp.isActive else { return }
        if #available(macOS 14.0, *) { NSApp.activate() } else { NSApp.activate(ignoringOtherApps: true) }
        if await settled() { return }
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.activates = true
        _ = try? await NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: configuration)
        _ = await settled()
    }
    private static func settled() async -> Bool {
        for _ in 0..<8 where !NSApp.isActive { try? await Task.sleep(for: .milliseconds(25)) }
        return NSApp.isActive
    }
}

/// Receives actions (currently only `retry`) from native status pages rendered by
/// `ShellStatusPageRenderer`.
final class ShellWebActionMessageHandler: NSObject, WKScriptMessageHandler {
    private let callback: @MainActor (String) -> Void

    init(callback: @escaping @MainActor (String) -> Void) {
        self.callback = callback
        super.init()
    }

    nonisolated func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        Task { @MainActor in
            guard let body = message.body as? [String: Any],
                  let action = body["action"] as? String
            else {
                return
            }
            self.callback(action)
        }
    }
}

final class ShellWebAppearanceHandler: NSObject, WKScriptMessageHandler {
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.frameInfo.isMainFrame, let choice = message.body as? String else { return }
        ReviewStyle.sync(choice)
    }
}

final class ShellWebLocaleMessageHandler: NSObject, WKScriptMessageHandler {
    private let callback: @MainActor (ShellLocale) -> Void

    init(callback: @escaping @MainActor (ShellLocale) -> Void) {
        self.callback = callback
        super.init()
    }

    nonisolated func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        Task { @MainActor in
            guard let body = message.body as? [String: Any],
                  let raw = body["locale"] as? String,
                  let locale = ShellLocale(rawValue: raw.lowercased())
            else {
                return
            }
            self.callback(locale)
        }
    }
}

@MainActor
final class LocalBridgeMessageHandler: NSObject, WKScriptMessageHandler {
    private let config: BridgeSecurityConfig
    private let bridge: MockShellBridge

    init(config: BridgeSecurityConfig, bridge: MockShellBridge) {
        self.config = config
        self.bridge = bridge
        super.init()
    }

    nonisolated func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        Task { @MainActor in
            _ = self.handle(messageBody: message.body)
        }
    }

    func handle(messageBody: Any) -> BridgeResponse {
        let dictionary = messageBody as? [String: Any]
        let command = dictionary?["command"] as? String ?? ""
        let token = dictionary?["token"] as? String ?? ""
        let payload = dictionary?["payload"] as? [String: String] ?? [:]
        return bridge.handle(
            BridgeRequest(command: command, token: token, payload: payload),
            expectedToken: config.token
        )
    }
}
