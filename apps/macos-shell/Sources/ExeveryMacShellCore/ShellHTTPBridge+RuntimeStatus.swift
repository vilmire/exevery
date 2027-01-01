import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

/// Runtime status for the web UI, and the response normalizers for the core
/// commands the bridge proxies. Every session is a host-metal one
/// (`host-metal:<instance-id>`).
extension ShellHTTPBridge {
    /// `GET /runtime-v2/status`: the state of a `host-metal:` session's app, or
    /// the idle engine for anything else.
    func handleRuntimeStatus(sessionFile: String?) -> ShellHTTPResponse {
        let trimmed = sessionFile?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        if trimmed.hasPrefix("host-metal:") {
            let rawInstanceID = String(trimmed.dropFirst("host-metal:".count)).trimmingCharacters(in: .whitespacesAndNewlines)
            let instanceID = rawInstanceID.isEmpty ? "none" : rawInstanceID
            return hostMetalRuntimeStatusResponse(instanceID: instanceID, sessionFile: trimmed)
        }
        return inactiveRuntimeStatusResponse()
    }

    func hostMetalRuntimeStatusResponse(instanceID: String, sessionFile: String) -> ShellHTTPResponse {
        let prefixPath = resolveHostMetalPrefixPath(instanceID: instanceID)
        let isRunning = instanceID != "none" && Self.isHostMetalPrefixRunning(prefixPath: prefixPath)
        let state = isRunning ? "app_running" : "stopped"
        let vmState = isRunning ? "guest_ready" : "exited"
        let displayState = isRunning ? "ready" : "stopped"
        let frameState = isRunning ? "fresh" : "waiting"
        let controlState = isRunning ? "ready" : "unavailable"
        let lifecycleState = isRunning ? "app_running" : "idle"
        let marker = isRunning ? "Running on the 3D Metal host engine." : "The 3D Metal session has ended."
        guard let logDir = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID)?.appendingPathComponent("logs", isDirectory: true).path else {
            return invalidInstanceIDResponse()
        }

        let result: [String: Any] = [
            "state": state,
            "session_file": sessionFile,
            "runtime_session": [
                "id": sessionFile,
                "session_id": sessionFile,
                "instance_id": instanceID,
                "state": state,
                "session_file": sessionFile,
                "started_at": ""
            ],
            "vm": [
                "state": vmState,
                "pid_identity": isRunning ? "verified" : "none",
                "guest": "macOS Host 3D Metal",
                "translation": "wow64fex",
                "wine": "Wine 11.0 (Host Metal)"
            ],
            "core_lifecycle": [
                "state": lifecycleState,
                "last_action": isRunning ? "open" : "stop",
                "last_marker": marker
            ],
            "display_session": [
                "state": displayState,
                "transport": "exevery-display",
                "readiness": displayState,
                "frame_state": frameState,
                "endpoint": isRunning ? "macdrv" : ""
            ],
            "control": [
                "state": controlState,
                "supported_actions": isRunning ? ["status", "stop", "diagnostics"] : [],
                "message": marker
            ],
            "diagnostics": [
                "log_bundle_path": logDir,
                "logs": [marker]
            ]
        ]
        return jsonResponse(statusCode: 200, object: result)
    }

    func inactiveRuntimeStatusResponse() -> ShellHTTPResponse {
        var recentLogs: [String] = []
        var latestLogPath = ""
        let instancesDir = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
        if let instDirs = try? FileManager.default.contentsOfDirectory(
            at: instancesDir,
            includingPropertiesForKeys: nil,
            options: [.skipsHiddenFiles]
        ) {
            // This answers a status poll, so it never reads a whole log: the
            // newest log is picked by mtime alone, and only its tail is read
            // (a Steam session log reaches several MB).
            var candidates: [(mtime: Date, url: URL)] = []
            for instDir in instDirs {
                let logsDir = instDir.appendingPathComponent("logs", isDirectory: true)
                guard let logFiles = try? FileManager.default.contentsOfDirectory(
                    at: logsDir,
                    includingPropertiesForKeys: [.contentModificationDateKey],
                    options: [.skipsHiddenFiles]
                ) else { continue }
                for logFile in logFiles where logFile.pathExtension == "log" {
                    let mtime = (try? logFile.resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
                    candidates.append((mtime, logFile))
                }
            }
            for candidate in candidates.sorted(by: { $0.mtime > $1.mtime }) {
                let tail = Self.lastNonEmptyLines(ofFileAt: candidate.url, count: 25)
                if !tail.isEmpty {
                    latestLogPath = candidate.url.path
                    recentLogs = tail
                    break
                }
            }
        }
        if recentLogs.isEmpty {
            recentLogs = ["Direct execution engine (Host-Metal) ready."]
        }
        let result: [String: Any] = [
            "state": "stopped",
            "session_file": "",
            "runtime_session": [
                "id": "no-active-session",
                "session_id": "no-active-session",
                "instance_id": "none",
                "state": "stopped",
                "session_file": "",
                "started_at": ""
            ],
            "vm": [
                "state": "exited",
                "pid_identity": "none",
                "guest": "macOS Host 3D Metal",
                "translation": "wow64fex",
                "wine": "Wine 11.0 (Host Metal)"
            ],
            "core_lifecycle": [
                "state": "idle",
                "last_action": "none",
                "last_marker": "host-metal-v1 ready"
            ],
            "display_session": [
                "state": "stopped",
                "transport": "exevery-display",
                "readiness": "stopped",
                "frame_state": "waiting",
                "endpoint": ""
            ],
            "control": [
                "state": "unavailable",
                "supported_actions": [],
                "message": "Direct execution engine (Host-Metal) ready."
            ],
            "diagnostics": [
                "log_bundle_path": latestLogPath,
                "logs": recentLogs
            ]
        ]
        return jsonResponse(statusCode: 200, object: result)
    }

    func normalizeCatalogList(_ body: Data) -> Data? {
        guard let object = try? JSONSerialization.jsonObject(with: body) as? [String: Any] else {
            return nil
        }
        let profiles = object["profiles"] as? [[String: Any]] ?? object["apps"] as? [[String: Any]] ?? []
        let apps = profiles.map { profile -> [String: Any] in
            let slug = profile["slug"] as? String ?? "unknown"
            let runtimePolicy = profile["runtime_policy"] as? [String: Any] ?? ["mode": "shared", "group": "general"]
            return [
                "slug": slug,
                "name": profile["display_name"] as? String ?? slug,
                "summary": profile["summary"] as? String ?? "",
                "support_level": profile["support_level"] as? String ?? "experimental",
                "risk_level": normalizeCatalogRiskLevel(profile["risk_level"] as? String),
                "runtime_policy": runtimePolicy,
                "launchable": profile["launchable"] as? Bool ?? true,
                "installer_download": profile["installer_download"] ?? NSNull(),
                "installer_source": profile["installer_source"] as? String ?? "user_supplied"
            ]
        }
        return try? JSONSerialization.data(withJSONObject: ["apps": apps], options: [.sortedKeys])
    }

    func normalizeCatalogRiskLevel(_ riskLevel: String?) -> String {
        switch riskLevel {
        case "experimental":
            return "experimental"
        default:
            return "standard"
        }
    }

    func normalizeRuntimeCacheStatus(_ body: Data) -> Data? {
        guard let object = try? JSONSerialization.jsonObject(with: body) as? [String: Any] else {
            return nil
        }
        let artifacts = object["artifacts"] as? [[String: Any]] ?? []
        let readyArtifacts = artifacts.compactMap { artifact -> String? in
            guard artifact["state"] as? String == "ready" else {
                return nil
            }
            return artifact["role"] as? String ?? artifact["filename"] as? String
        }
        // The download size shown before the user starts it, summed from the
        // manifest so that it is what is really fetched.
        let totalBytes = artifacts.reduce(0) { sum, artifact in
            sum + ((artifact["expected_size_bytes"] as? NSNumber)?.int64Value
                ?? (artifact["size_bytes"] as? NSNumber)?.int64Value
                ?? 0)
        }
        var receivedBytes: Int64 = 0
        var activeArtifact: String?
        for artifact in artifacts {
            let state = artifact["state"] as? String ?? "missing"
            if state == "ready" {
                receivedBytes += (artifact["size_bytes"] as? NSNumber)?.int64Value
                    ?? (artifact["expected_size_bytes"] as? NSNumber)?.int64Value
                    ?? 0
            } else if let partial = (artifact["partial_size_bytes"] as? NSNumber)?.int64Value, partial > 0 {
                receivedBytes += partial
                if activeArtifact == nil {
                    activeArtifact = artifact["filename"] as? String ?? artifact["role"] as? String
                }
            }
        }
        let runtimeID = object["runtime_id"] as? String ?? object["manifest_id"] as? String ?? "unknown-runtime"
        let artifactCacheDir = object["artifact_cache_dir"] as? String ?? object["cache_dir"] as? String ?? ""
        var status = object["status"] as? String ?? "missing"
        if runtimeID == ShellRuntimePaths.hostMetalRuntimeID && status == "ready" {
            if !artifactCacheDir.isEmpty
                && !ShellRuntimePaths.isHostMetalRuntimeReady(atPath: artifactCacheDir)
                && !ShellRuntimePaths.isHostMetalRuntimeReady(atPath: resolveEffectiveMetalRuntimeDirectory()) {
                status = "invalid"
            }
        }
        var result: [String: Any] = [
            "status": status,
            "runtime_id": runtimeID,
            "revision": object["revision"] as? String ?? "unknown-revision",
            "artifact_cache_dir": artifactCacheDir,
            "verified_artifacts": readyArtifacts
        ]
        // Omitted rather than sent as 0 when the manifest declares no sizes:
        // the UI can then say nothing about size instead of promising "0 MB".
        if totalBytes > 0 {
            result["download_total_bytes"] = totalBytes
        }
        if receivedBytes > 0 {
            result["download_received_bytes"] = receivedBytes
        }
        if let activeArtifact {
            result["download_active_artifact"] = activeArtifact
        }
        return try? JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
    }

    func normalizeLifecycleActionResult(_ body: Data, action: String, target fallbackTarget: String) -> Data? {
        guard let text = String(data: body, encoding: .utf8) else {
            return nil
        }
        let events = text
            .components(separatedBy: .newlines)
            .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
            .filter { !$0.isEmpty }
            .compactMap { line -> [String: Any]? in
                try? JSONSerialization.jsonObject(with: Data(line.utf8)) as? [String: Any]
            }
        guard let lastEvent = events.last else {
            return nil
        }

        let target = lastEvent["instance_id"] as? String
            ?? lastEvent["target"] as? String
            ?? lastEvent["profile_slug"] as? String
            ?? fallbackTarget
        let detail = lastEvent["message"] as? String
            ?? lastEvent["marker"] as? String
            ?? lastEvent["status"] as? String
            ?? lastEvent["event"] as? String
            ?? ""
        var message = "shell-http \(action) completed for \(target)"
        if !detail.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            message += ": \(detail)"
        }

        let result: [String: Any] = [
            "ok": true,
            "mode": "shell-http",
            "message": message
        ]
        return try? JSONSerialization.data(withJSONObject: result, options: [.sortedKeys])
    }
}
