import AppKit
import WebKit

/// An app can extend the Mac setup step with permissions for its own features.
@MainActor public protocol ShellPermissionProvider: AnyObject {
    var permissionState: [String: Bool] { get }
    func requestPermission(_ name: String) async
}

@MainActor final class ShellPermissionsMessageHandler: NSObject, WKScriptMessageHandlerWithReply {
    private weak var provider: (any ShellPermissionProvider)?

    init(provider: (any ShellPermissionProvider)?) {
        self.provider = provider
    }

    func userContentController(
        _ userContentController: WKUserContentController, didReceive message: WKScriptMessage
    ) async -> (Any?, String?) {
        guard message.frameInfo.isMainFrame, let body = message.body as? [String: String] else {
            return (nil, "Invalid permission request")
        }
        return (await handle(body), nil)
    }

    func handle(_ body: [String: String]) async -> [String: Bool] {
        if body["action"] == "ask", let name = body["permission"] {
            if name == "localNetwork" {
                if ShellLocalNetwork.requested {
                    if let url = URL(string: "x-apple.systempreferences:com.apple.settings.PrivacySecurity.extension?privacy-localnetwork") {
                        _ = NSWorkspace.shared.open(url)
                    }
                } else {
                    ShellLocalNetwork.request()
                }
            } else if provider?.permissionState[name] != nil {
                await provider?.requestPermission(name)
            }
        }
        var state = provider?.permissionState ?? [:]
        state["localNetworkRequested"] = ShellLocalNetwork.requested
        return state
    }
}
