import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    func launcherLinksPayload() -> [String: Any] {
        let ours = shellAppBundleURL?.resolvingSymlinksInPath().standardizedFileURL
        let links: [[String: Any]] = ShellLauncherLinks.schemes.map { entry in
            let handler = urlHandlerRegistry.currentHandler(forScheme: entry.scheme)
            var row: [String: Any] = [
                "scheme": entry.scheme,
                "launcher": entry.launcher,
                "handled_by_exevery": handler.map { $0.resolvingSymlinksInPath().standardizedFileURL } == ours && ours != nil,
            ]
            if let handler {
                row["handler_name"] = FileManager.default.displayName(atPath: handler.path)
                    .replacingOccurrences(of: ".app", with: "")
            }
            return row
        }
        let instances = URL(fileURLWithPath: config.context.dataDirectory).appendingPathComponent("instances")
        let ids = (try? FileManager.default.contentsOfDirectory(atPath: instances.path)) ?? []
        let active = loopbackAliasStore.activeAddresses()
        let addresses: [[String: Any]] = ids.sorted().compactMap { id in
            guard let directory = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: id),
                  let address = try? ShellLoopbackAliases.required(in: directory),
                  FileManager.default.fileExists(atPath: directory.appendingPathComponent("instance.json").path)
            else { return nil }
            return ["launcher": instanceDisplayName(instanceID: id) ?? id,
                    "address": address, "active": active.contains(address)]
        }
        return ["ok": true, "can_claim": shellAppBundleURL != nil, "links": links, "addresses": addresses]
    }

    func handleLauncherLinksGet() -> ShellHTTPResponse {
        jsonResponse(statusCode: 200, object: launcherLinksPayload())
    }

    /// Makes Exevery the app macOS opens `scheme:` links with. Only on the
    /// user's request: a native Mac launcher may own the scheme.
    func handleLauncherLinksClaim(scheme: String) -> ShellHTTPResponse {
        let normalized = scheme.lowercased()
        guard ShellLauncherLinks.launcher(for: normalized) != nil else {
            return errorResponse(statusCode: 400, code: "invalid_launcher_link", message: "Unsupported launcher link scheme.")
        }
        guard let app = shellAppBundleURL else {
            return errorResponse(statusCode: 409, code: "not_an_app_bundle", message: "A development build cannot open links.")
        }
        // Claim every scheme of the same launcher together: Battle.net's
        // sign-in may come back on either of its two.
        let launcher = ShellLauncherLinks.launcher(for: normalized)
        let schemes = ShellLauncherLinks.schemes.filter { $0.launcher == launcher }.map(\.scheme)
        for item in schemes where !urlHandlerRegistry.makeDefault(appURL: app, forScheme: item) {
            return errorResponse(statusCode: 409, code: "launcher_link_claim_failed", message: "macOS did not make Exevery the app for \(item): links.")
        }
        return jsonResponse(statusCode: 200, object: launcherLinksPayload())
    }

    /// Root-store certificates of every instance prefix, re-parsed only when
    /// a prefix's registry files change: system.reg runs to megabytes.
    func instancePrefixRootCertificates(only instanceID: String? = nil) -> [Data] {
        let instances = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            .appendingPathComponent("instances", isDirectory: true)
        let ids = (try? FileManager.default.contentsOfDirectory(atPath: instances.path)) ?? []
        var result: [Data] = []
        for id in ids.sorted() where !id.hasPrefix(".") && (instanceID == nil || instanceID == id) {
            let prefix = resolveHostMetalPrefixPath(instanceID: id)
            let stamp = ["system.reg", "user.reg"].map { name -> String in
                let attrs = try? FileManager.default.attributesOfItem(atPath: (prefix as NSString).appendingPathComponent(name))
                return "\((attrs?[.modificationDate] as? Date)?.timeIntervalSince1970 ?? 0):\((attrs?[.size] as? NSNumber)?.intValue ?? 0)"
            }.joined(separator: "|")
            launcherCertificateCacheLock.lock()
            let cached = launcherCertificateCache[prefix]
            launcherCertificateCacheLock.unlock()
            if let cached, cached.stamp == stamp {
                result += cached.certificates
                continue
            }
            let certificates = ShellLauncherCertificates.windowsRootCertificates(prefixPath: prefix)
            launcherCertificateCacheLock.lock()
            launcherCertificateCache[prefix] = (stamp, certificates)
            launcherCertificateCacheLock.unlock()
            result += certificates
        }
        return result
    }

    /// The certificates a template's launcher made: from its prefixes' Root
    /// store, or, when none is there, from its running server.
    func launcherCertificates(_ template: ShellLauncherCertificates.Template) -> [Data] {
        var found: [Data] = []
        for der in instancePrefixRootCertificates()
        where !found.contains(der) && launcherCertificateStore.certificate(der, covers: template.hostname) {
            found.append(der)
        }
        if found.isEmpty, let live = launcherCertificateStore.presentedCertificate(hostname: template.hostname, port: template.port),
           launcherCertificateStore.certificate(live, covers: template.hostname) {
            found.append(live)
        }
        return found
    }

    func launcherCertificateStatus(_ certificates: [Data], _ template: ShellLauncherCertificates.Template) -> ShellLauncherCertificates.Status {
        if certificates.isEmpty { return .notFound }
        return certificates.allSatisfy { launcherCertificateStore.isTrusted($0, hostname: template.hostname) } ? .trusted : .untrusted
    }

    func launcherCertificatesPayload() -> [String: Any] {
        let rows: [[String: Any]] = ShellLauncherCertificates.templates.map { template in
            [
                "id": template.id,
                "launcher": template.launcher,
                "hostname": template.hostname,
                "status": launcherCertificateStatus(launcherCertificates(template), template).rawValue,
            ]
        }
        return ["ok": true, "certificates": rows]
    }

    /// Trusts the certificate a launcher's running server presents. Only on
    /// the user's request: it changes their login keychain.
    func handleLauncherCertificateTrust(id: String, instanceID: String? = nil) -> ShellHTTPResponse {
        guard let template = ShellLauncherCertificates.template(id: id) else {
            return errorResponse(statusCode: 400, code: "invalid_launcher_certificate", message: "Unknown launcher certificate.")
        }
        let certificates: [Data]
        if let instanceID {
            // Setup consent covers only the certificate created in this environment.
            // A different launcher can already be listening on the same port.
            let matching = Set(instancePrefixRootCertificates(only: instanceID).filter {
                launcherCertificateStore.certificate($0, covers: template.hostname)
            })
            guard matching.count <= 1 else {
                return errorResponse(statusCode: 409, code: "ambiguous_launcher_certificate", message: "Multiple sign-in certificates.")
            }
            if matching.isEmpty {
                return jsonResponse(statusCode: 200, object: ["ok": true, "certificates": [], "pending": true])
            }
            certificates = Array(matching)
        } else {
            certificates = launcherCertificates(template)
        }
        guard !certificates.isEmpty else {
            return errorResponse(statusCode: 409, code: "launcher_certificate_not_found", message: "\(template.launcher) has not made its sign-in certificate yet. Install it and sign in once.")
        }
        for der in certificates where !launcherCertificateStore.isTrusted(der, hostname: template.hostname) {
            guard launcherCertificateStore.trust(der, hostname: template.hostname) else {
                return errorResponse(statusCode: 409, code: "launcher_certificate_trust_failed", message: "macOS did not trust \(template.launcher)'s certificate.")
            }
        }
        return jsonResponse(statusCode: 200, object: launcherCertificatesPayload())
    }

    /// A link Exevery opens: a fixed launcher scheme, or a Windows app's own
    /// scheme the user connected in Settings (the helper declares exactly
    /// those), so a link can start an environment only after that choice.
    /// Anything else reaching the bridge fails closed.
    func acceptsLauncherLink(_ uri: String) -> Bool {
        guard let scheme = ShellWebLinks.scheme(of: uri), ShellWebLinks.isDeliverable(uri: uri) else { return false }
        return ShellLauncherLinks.launcher(for: scheme) != nil
            || ShellWebLinks.declaredSchemes(dataDirectory: config.context.dataDirectory).contains(scheme)
    }

    /// Hands a launcher link to the Windows app that registered its scheme.
    /// If that app is not running it is started first, then the link is
    /// delivered once its session is up. Progress and the outcome go to the
    /// UI as `launcher_link` events.
    public func openLauncherLink(_ uri: String) {
        // Fixed launcher links come from the app itself, those that Windows apps
        // registered through the web-links helper. Core answers no_handler for a
        // scheme no environment took.
        guard acceptsLauncherLink(uri), let scheme = ShellWebLinks.scheme(of: uri),
              Self.storageImageGate.beginMutation() else { return }
        launcherLinkLock.lock()
        let fresh = launcherLinkInFlight.insert(uri).inserted
        launcherLinkLock.unlock()
        guard fresh else {
            Self.storageImageGate.finishMutation()
            return
        }
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            defer { Self.storageImageGate.finishMutation() }
            guard let self else { return }
            _ = try? self.refreshPrefixLibraries()
            defer {
                self.launcherLinkLock.lock()
                self.launcherLinkInFlight.remove(uri)
                self.launcherLinkLock.unlock()
            }
            // A Windows app's own link is told by its environment's name.
            var launcher = ShellLauncherLinks.launcher(for: scheme) ?? scheme
            func publish(_ status: String, _ extra: [String: Any] = [:]) {
                var payload: [String: Any] = ["status": status, "scheme": scheme, "launcher": launcher]
                payload.merge(extra) { _, new in new }
                self.eventHub.publish(type: "launcher_link", payload: payload)
                self.pendingOpenFilesLock.lock()
                self.pendingLauncherLinkNotices.append(payload)
                self.pendingOpenFilesLock.unlock()
            }
            func route() -> [String: Any]? {
                var args = ["container", "open-uri", "--data-dir", self.config.context.dataDirectory, "--uri", uri]
                if let runner = self.config.context.metalRunnerPath, !runner.isEmpty {
                    args += ["--runner", ShellRuntimePaths.resolveExistingExecutablePath(runner)]
                }
                if let rtDir = self.resolveEffectiveMetalRuntimeDirectory(), !rtDir.isEmpty {
                    args += ["--runtime-dir", rtDir]
                }
                args.append("--json")
                let response = self.proxyExeveryCore(args: args, responseFormat: .json)
                guard response.statusCode == 200 else { return nil }
                return (try? JSONSerialization.jsonObject(with: response.body)) as? [String: Any]
            }
            guard var result = route() else { return publish("failed") }
            if ShellLauncherLinks.launcher(for: scheme) == nil,
               let name = (result["candidates"] as? [[String: Any]])?.first?["display_name"] as? String, !name.isEmpty {
                launcher = name
            }
            if result["status"] as? String == "not_running",
               let first = (result["candidates"] as? [[String: Any]])?.first,
               let instanceID = first["instance_id"] as? String,
               result["start"] as? String == "uri" {
                // The link's handler opens one link and is not a launcher that
                // must be up first: the session starts by opening it, as
                // Windows would (`start <link>`).
                publish("launching", ["instance_id": instanceID])
                let launch = self.dispatchHostMetalOpen(instanceID: instanceID, registrationID: nil, utility: "url:\(uri)")
                return publish((200..<300).contains(launch.statusCode) ? "forwarded" : "failed", ["instance_id": instanceID])
            }
            if result["status"] as? String == "not_running",
               let first = (result["candidates"] as? [[String: Any]])?.first,
               let instanceID = first["instance_id"] as? String {
                publish("launching", ["instance_id": instanceID])
                let body = try? JSONSerialization.data(withJSONObject: ["instance_id": instanceID])
                let launch = self.handleContainerLaunchMetal(body: body)
                guard (200..<300).contains(launch.statusCode) else {
                    return publish("failed", ["instance_id": instanceID])
                }
                // The launcher's session has to be up before it can take the link.
                let deadline = Date().addingTimeInterval(120)
                repeat {
                    Thread.sleep(forTimeInterval: 2)
                    guard let next = route() else { return publish("failed", ["instance_id": instanceID]) }
                    result = next
                } while result["status"] as? String == "not_running" && Date() < deadline
            }
            switch result["status"] as? String {
            case "forwarded":
                publish("forwarded", ["instance_id": result["instance_id"] ?? ""])
            case "no_handler":
                publish("no_handler")
            default:
                publish("failed", ["instance_id": result["instance_id"] ?? ""])
            }
        }
    }
}
