import CryptoKit
import Foundation

enum ShortcutReview {
    static func launchBody(instanceID: String, registrationID: String?) -> String {
        var body = ["instance_id": instanceID]
        if let registrationID, !registrationID.isEmpty {
            body["registration_id"] = registrationID
        }
        return (try? JSONSerialization.data(withJSONObject: body, options: [.sortedKeys]))
            .flatMap { String(data: $0, encoding: .utf8) } ?? "{}"
    }

    static func assignment(instanceID: String, registrationID: String?) -> String {
        let json = launchBody(instanceID: instanceID, registrationID: registrationID)
        return "BODY='" + json.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }

    // Bundle identifiers fold case and punctuation. Check the exact launch destination too.
    static func targets(_ launcher: String, instanceID: String, registrationID: String?) -> Bool {
        let bodies = launcher.components(separatedBy: "\n").filter { $0.hasPrefix("BODY=") }
        return bodies == [assignment(instanceID: instanceID, registrationID: registrationID)]
    }

    static func matches(instanceID: String, registrationID: String,
                        instance: Data, createdAt: String, registrations: Data?, revision: String?,
                        label: String, customName: String?, fallbackPath: String?, reviewedPath: String?) -> Bool {
        guard !createdAt.isEmpty,
              let record = try? JSONSerialization.jsonObject(with: instance) as? [String: Any],
              record["instance_id"] as? String == instanceID,
              record["created_at"] as? String == createdAt,
              !registrationID.isEmpty else { return false }
        guard let registrations else {
            return registrationID == "primary" && revision == nil && reviewedPath == (fallbackPath ?? "Default entrypoint")
        }
        guard let document = try? JSONSerialization.jsonObject(with: registrations) as? [String: Any],
              let rows = document["registrations"] as? [[String: Any]],
              revision == SHA256.hash(data: registrations).map({ String(format: "%02x", $0) }).joined() else { return false }
        let matches = rows.filter { $0["id"] as? String == registrationID }
        guard matches.count == 1 else { return false }
        let name = customName ?? (matches[0]["label"] as? String) ?? ""
        return label == (name.isEmpty ? registrationID : name)
    }
}
