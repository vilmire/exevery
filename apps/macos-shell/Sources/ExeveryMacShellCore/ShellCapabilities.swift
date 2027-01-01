public struct ShellCapabilities: Equatable, Sendable {
    public let bridgeMode: String
    public let canOpenFilePicker: Bool
    public let canHostWebView: Bool
    public let canLaunchExeveryCore: Bool

    public init(
        bridgeMode: String,
        canOpenFilePicker: Bool,
        canHostWebView: Bool,
        canLaunchExeveryCore: Bool
    ) {
        self.bridgeMode = bridgeMode
        self.canOpenFilePicker = canOpenFilePicker
        self.canHostWebView = canHostWebView
        self.canLaunchExeveryCore = canLaunchExeveryCore
    }

    public static let fixture = ShellCapabilities(
        bridgeMode: "mock",
        canOpenFilePicker: true,
        canHostWebView: true,
        canLaunchExeveryCore: false
    )

    public var asPayload: [String: String] {
        [
            "bridgeMode": bridgeMode,
            "canOpenFilePicker": String(canOpenFilePicker),
            "canHostWebView": String(canHostWebView),
            "canLaunchExeveryCore": String(canLaunchExeveryCore)
        ]
    }
}
