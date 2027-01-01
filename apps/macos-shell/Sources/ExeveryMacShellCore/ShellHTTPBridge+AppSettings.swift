import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    /// A locale name the core can look up (`ja_JP.UTF-8`, `ko-KR`), or `auto`.
    /// Anything else is refused rather than written into the instance.
    static func isPlausibleLocaleValue(_ value: String) -> Bool {
        guard !value.isEmpty, value.count <= 32 else { return false }
        return value.unicodeScalars.allSatisfy { CharacterSet.alphanumerics.contains($0) || "_.-@".unicodeScalars.contains($0) }
            && value.unicodeScalars.allSatisfy { $0.isASCII }
    }

    /// `<instance>/locale.txt` is what the core reads first when it picks the
    /// Windows locale; `auto` (or empty) removes it so the Mac's language wins.
    static func writeInstanceLocale(instanceURL: URL, locale: String) {
        let localeFile = instanceURL.appendingPathComponent("locale.txt")
        if locale.isEmpty || locale == "auto" {
            try? FileManager.default.removeItem(at: localeFile)
        } else {
            try? FileManager.default.createDirectory(at: instanceURL, withIntermediateDirectories: true)
            try? (locale + "\n").write(to: localeFile, atomically: true, encoding: .utf8)
        }
    }

    /// Per-app prefix snapshots, longest suffix first.
    static let snapshotRoutes: [(suffix: String, method: ShellHTTPMethod, action: String)] = [
        ("/snapshots/restore", .post, "restore"),
        ("/snapshots/delete", .post, "delete"),
        ("/snapshots", .post, "create"),
        ("/snapshots", .get, "list")
    ]

    /// Maps core's snapshot refusals (leading code tokens from
    /// exevery-core/src/snapshot.rs) to HTTP statuses. Nothing here stops a
    /// running app; a refusal is passed through for the UI to explain.
    public static func classifySnapshotFailure(_ stderr: String) -> (status: Int, code: String, message: String) {
        if stderr.contains("instance_running") {
            return (409, "instance_running", "Quit the app before taking or restoring a snapshot.")
        }
        if stderr.contains("snapshot_insufficient_space") {
            return (507, "insufficient_disk_space", "There is not enough free disk space for a snapshot.")
        }
        if stderr.contains("snapshot_not_found") || stderr.contains("instance_not_found") {
            return (404, "snapshot_not_found", "That snapshot no longer exists.")
        }
        if stderr.contains("prefix_location_unavailable") {
            return (409, "prefix_location_unavailable", "Reconnect the selected Exevery library and try again.")
        }
        if stderr.contains("snapshot_unsupported_prefix") {
            return (409, "snapshot_unsupported_prefix", "Snapshots are not available for an app stored in a custom location.")
        }
        if stderr.contains("invalid_snapshot_request") || stderr.contains("instance id") {
            return (400, "invalid_snapshot_request", "The snapshot request was not valid.")
        }
        return (502, "exevery_core_failed", "exevery-core exited with a nonzero status.")
    }

    func handleSnapshots(instanceID: String, action: String, body: Data?) -> ShellHTTPResponse {
        let object = (body?.isEmpty ?? true) ? [:] : jsonObject(in: body)
        guard let object else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        var args = ["snapshot", action, "--instance", instanceID, "--data-dir", config.context.dataDirectory]
        if let raw = object["lifecycle_guard"] {
            guard let argument = checkedLifecycleArgument(raw, instanceID: instanceID) else {
                return changedLifecycleTarget()
            }
            args.append(argument)
        }
        switch action {
        case "restore", "delete":
            guard let snapshotID = trimmedString("snapshot_id", in: object) ?? trimmedString("snapshotId", in: object) else {
                return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: snapshot_id.")
            }
            args += ["--snapshot", snapshotID]
        case "create":
            args += ["--reason", trimmedString("reason", in: object) ?? "manual"]
        default:
            break
        }
        args.append("--json")
        do {
            let data = try executor.run(args: args)
            guard (try? JSONSerialization.jsonObject(with: data)) != nil else {
                return errorResponse(statusCode: 502, code: "exevery_core_invalid_response", message: "exevery-core returned a response that did not match the expected format.")
            }
            if action != "list" {
                eventHub.publish(type: "instances.changed", payload: ["reason": "snapshot-\(action)", "target": instanceID])
            }
            return ShellHTTPResponse(statusCode: 200, body: data)
        } catch ExeveryCoreExecutorError.processFailed(let exitCode, let stderr) {
            let failure = Self.classifySnapshotFailure(stderr)
            return errorResponse(
                statusCode: failure.status,
                code: failure.code,
                message: failure.message,
                details: compactDetails(["exit_code": Int(exitCode), "stderr_excerpt": compactExcerpt(stderr)])
            )
        } catch {
            return errorResponse(statusCode: 502, code: "exevery_core_launch_failed", message: "Failed to launch exevery-core.", details: compactDetails(["error": String(describing: error)]))
        }
    }

    func handleAppLocaleSet(instanceID: String, locale: String) -> ShellHTTPResponse {
        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return invalidInstanceIDResponse()
        }
        guard FileManager.default.fileExists(atPath: instanceURL.appendingPathComponent("instance.json").path) else {
            return errorResponse(statusCode: 404, code: "instance_not_found", message: "Instance not found: \(instanceID)")
        }
        let trimmed = locale.trimmingCharacters(in: .whitespacesAndNewlines)
        guard trimmed.isEmpty || Self.isPlausibleLocaleValue(trimmed) else {
            return errorResponse(statusCode: 400, code: "invalid_locale", message: "locale must be a locale name such as ja_JP.UTF-8, or auto.")
        }
        Self.writeInstanceLocale(instanceURL: instanceURL, locale: trimmed)
        eventHub.publish(type: "instances.changed", payload: [
            "reason": "locale-set",
            "target": instanceID
        ])
        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "instance_id": instanceID,
            "locale": trimmed.isEmpty ? "auto" : trimmed
        ])
    }

    /// An empty path goes back to the default fonts. Core applies the choice at the next launch.
    func handleAppFontSet(instanceID: String, path: String) -> ShellHTTPResponse {
        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return invalidInstanceIDResponse()
        }
        guard FileManager.default.fileExists(atPath: instanceURL.appendingPathComponent("instance.json").path) else {
            return errorResponse(statusCode: 404, code: "instance_not_found", message: "Instance not found.")
        }
        let fontFile = instanceURL.appendingPathComponent("font-override.txt")
        if path.isEmpty {
            try? FileManager.default.removeItem(at: fontFile)
        } else {
            guard ["ttf", "otf", "ttc"].contains((path as NSString).pathExtension.lowercased()),
                  FileManager.default.isReadableFile(atPath: path) else {
                return errorResponse(statusCode: 400, code: "invalid_font_file", message: "Choose a readable .ttf, .otf or .ttc font file.")
            }
            do {
                try (path + "\n").write(to: fontFile, atomically: true, encoding: .utf8)
            } catch {
                return errorResponse(statusCode: 500, code: "font_override_write_failed", message: "Could not save the font choice.")
            }
        }
        eventHub.publish(type: "instances.changed", payload: [
            "reason": "font-set",
            "target": instanceID
        ])
        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "instance_id": instanceID,
            "font_override": path
        ])
    }

    func handleAppChangeExecutable(body: Data?) -> ShellHTTPResponse {
        guard let object = jsonObject(in: body) else {
            return errorResponse(statusCode: 400, code: "malformed_json_body", message: "Request body must be a JSON object.")
        }
        guard let instanceID = trimmedString("instance_id", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: instance_id.")
        }
        guard let relativeExe = trimmedString("relative_exe_path", in: object) else {
            return errorResponse(statusCode: 400, code: "missing_required_field", message: "Missing required JSON field: relative_exe_path.")
        }
        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return invalidInstanceIDResponse()
        }
        guard FileManager.default.fileExists(atPath: instanceURL.appendingPathComponent("instance.json").path) else {
            return errorResponse(statusCode: 404, code: "instance_not_found", message: "Instance not found: \(instanceID)")
        }
        let label = instanceDisplayName(instanceID: instanceID) ?? instanceID
        let normalizedRel = relativeExe.precomposedStringWithCanonicalMapping
        let guestPath = Self.folderAppPath(instanceID: instanceID, relative: normalizedRel)
        guard updateInstancePrimaryRegistration(instanceID: instanceID, label: label, guestTargetPath: guestPath) else {
            return errorResponse(statusCode: 500, code: "registration_write_failed", message: "Change executable failed.")
        }
        eventHub.publish(type: "instances.changed", payload: [
            "reason": "change-executable",
            "target": instanceID
        ])
        return jsonResponse(statusCode: 200, object: [
            "ok": true,
            "instance_id": instanceID,
            "relative_executable_path": normalizedRel,
            "guest_path": guestPath
        ])
    }
}
