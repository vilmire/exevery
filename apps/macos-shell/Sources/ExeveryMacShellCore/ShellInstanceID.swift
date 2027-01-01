import Foundation

/// Decides whether an instance id from a request may be joined onto
/// `<data-dir>/instances/`.
///
/// exevery-core makes ids of lowercase `[a-z0-9._-]`
/// (`instance::validate_instance_id_shape`). This accepts those plus uppercase,
/// and nothing that can name a parent or another directory. A leading dot is
/// refused: dot-names in that folder are the bridge's own, never an app.
public enum ShellInstanceID {
    public static func isValid(_ instanceID: String) -> Bool {
        guard !instanceID.isEmpty, instanceID.utf8.count <= 255,
              !instanceID.hasPrefix(".")
        else {
            return false
        }
        return instanceID.unicodeScalars.allSatisfy { scalar in
            switch scalar {
            case "a"..."z", "A"..."Z", "0"..."9", ".", "_", "-":
                return true
            default:
                return false
            }
        }
    }

    /// `<data-dir>/instances/<instanceID>/`, or nil when the id is invalid or
    /// the resolved directory is not a direct child of the resolved instances
    /// root (an instance directory that is a symlink out of the root, say).
    /// The returned URL is the unresolved path; resolving is only for that check.
    public static func directoryURL(dataDirectory: String, instanceID: String) -> URL? {
        guard isValid(instanceID) else {
            return nil
        }
        let root = URL(fileURLWithPath: dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
        let candidate = root.appendingPathComponent(instanceID, isDirectory: true)
        let resolvedRoot = root.standardizedFileURL.resolvingSymlinksInPath()
        let resolvedCandidate = candidate.standardizedFileURL.resolvingSymlinksInPath()
        guard resolvedCandidate.deletingLastPathComponent().standardizedFileURL.path == resolvedRoot.path,
              resolvedCandidate.lastPathComponent == instanceID
        else {
            return nil
        }
        return candidate
    }
}
