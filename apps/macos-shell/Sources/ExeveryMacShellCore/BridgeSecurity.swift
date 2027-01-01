import Foundation

public struct BridgeHandlerName: RawRepresentable, Equatable, Hashable, Sendable {
    public let rawValue: String

    public init(rawValue: String) {
        self.rawValue = rawValue
    }
}

public struct BridgeToken: RawRepresentable, Equatable, Hashable, Sendable {
    public let rawValue: String

    public init(rawValue: String) {
        self.rawValue = rawValue
    }

    public static func generate() -> BridgeToken {
        BridgeToken(rawValue: UUID().uuidString)
    }
}

public struct BridgeSecurityConfig: Equatable, Sendable {
    public let handlerName: BridgeHandlerName
    public let token: BridgeToken

    public init(
        handlerName: BridgeHandlerName = BridgeHandlerName(rawValue: "exeveryBridge"),
        token: BridgeToken = .generate()
    ) {
        self.handlerName = handlerName
        self.token = token
    }
}

public enum ShellBridgeCommand: String, CaseIterable, Equatable, Hashable, Sendable {
    case health
    case shellCapabilities = "shell.capabilities"
    case logMessage = "log.message"
    case openFilePicker = "shell.openFilePicker"
}

public struct BridgeRequest: Equatable, Sendable {
    public let command: String
    public let token: String
    public let payload: [String: String]

    public init(command: String, token: String, payload: [String: String]) {
        self.command = command
        self.token = token
        self.payload = payload
    }
}

public enum BridgeResponseStatus: String, Equatable, Sendable {
    case ok
    case rejected
}

public struct BridgeResponse: Equatable, Sendable {
    public let status: BridgeResponseStatus
    public let command: String
    public let error: String?
    public let payload: [String: String]

    public init(
        status: BridgeResponseStatus,
        command: String,
        error: String? = nil,
        payload: [String: String] = [:]
    ) {
        self.status = status
        self.command = command
        self.error = error
        self.payload = payload
    }
}

public final class MockShellBridge {
    private let allowedCommands: Set<ShellBridgeCommand>
    public private(set) var actionLog: [String] = []

    public init(allowedCommands: Set<ShellBridgeCommand> = Set(ShellBridgeCommand.allCases)) {
        self.allowedCommands = allowedCommands
    }

    public func handle(_ request: BridgeRequest, expectedToken: BridgeToken) -> BridgeResponse {
        guard request.token == expectedToken.rawValue else {
            return BridgeResponse(
                status: .rejected,
                command: request.command,
                error: "invalid_bridge_token"
            )
        }

        guard let command = ShellBridgeCommand(rawValue: request.command), allowedCommands.contains(command) else {
            return BridgeResponse(
                status: .rejected,
                command: request.command,
                error: "unknown_or_forbidden_command"
            )
        }

        actionLog.append(command.rawValue)
        return BridgeResponse(
            status: .ok,
            command: command.rawValue,
            payload: stubPayload(for: command)
        )
    }

    private func stubPayload(for command: ShellBridgeCommand) -> [String: String] {
        switch command {
        case .health:
            return ["mode": "mock", "ok": "true"]
        case .shellCapabilities:
            return ShellCapabilities.fixture.asPayload
        case .logMessage:
            return ["recorded": "true"]
        case .openFilePicker:
            return ["status": "stubbed", "path": ""]
        }
    }
}
