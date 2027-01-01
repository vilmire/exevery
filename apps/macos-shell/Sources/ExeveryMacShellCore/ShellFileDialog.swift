import Foundation

public enum ShellFileDialogKind: String, Equatable, Sendable {
    case file
    case folder
    case icon
    /// A picture of the user's own.
    case picture
    /// A file the user downloaded for Exevery itself.
    case download
    /// A recipe someone shared as a text file.
    case recipe
}

public struct ShellFileDialogResult: Equatable, Sendable {
    public let path: String?
    public let cancelled: Bool

    public init(path: String?, cancelled: Bool) {
        self.path = path
        self.cancelled = cancelled
    }
}

public protocol ShellFileDialogProvider: AnyObject, Sendable {
    func selectPath(kind: ShellFileDialogKind) -> ShellFileDialogResult
    func selectExternalDrivePath() -> ShellFileDialogResult
    /// Picks a Windows program (.exe), opening in `directory` when given.
    func selectProgramPath(startingIn directory: String?) -> ShellFileDialogResult
    func selectRegistrationPath(startingIn directory: String?) -> ShellFileDialogResult
    /// Where to save a file, asked with a save panel.
    func selectSavePath(suggestedName: String) -> ShellFileDialogResult
}

public extension ShellFileDialogProvider {
    func selectExternalDrivePath() -> ShellFileDialogResult {
        selectPath(kind: .folder)
    }

    func selectProgramPath(startingIn directory: String?) -> ShellFileDialogResult {
        selectPath(kind: .file)
    }

    func selectRegistrationPath(startingIn directory: String?) -> ShellFileDialogResult {
        selectProgramPath(startingIn: directory)
    }

    func selectSavePath(suggestedName: String) -> ShellFileDialogResult {
        ShellFileDialogResult(path: nil, cancelled: true)
    }
}
