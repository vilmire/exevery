import CryptoKit
import Foundation
#if canImport(AppKit)
import AppKit
#endif

/// Links a website hands a Windows app (a "Play" button opening `neople://…`):
/// any scheme an app's installer registered in its Windows environment. macOS
/// opens a scheme only with an app that declares it, so Exevery keeps a small
/// helper applet whose Info.plist declares the schemes the user let it open. The
/// applet hands each link to the running shell (`/launcher-links/open`), which
/// routes it to the environment that registered the scheme (`container open-uri`).
public enum ShellWebLinks {
    public static let helperName = "Exevery Links"

    /// Launch Services associates schemes with bundle identifiers. Separate
    /// data profiles each have a helper that forwards to their own bridge.
    public static func helperBundleIdentifier(dataDirectory: String) -> String {
        let path = ShellDataProfile.canonicalDataDirectoryPath(
            URL(fileURLWithPath: dataDirectory, isDirectory: true)
        )
        let digest = SHA256.hash(data: Data(path.utf8))
        let suffix = digest.prefix(16).map { String(format: "%02x", $0) }.joined()
        return "app.exevery.weblinks.\(suffix)"
    }

    /// Where the helper lives, inside the data directory: it is Exevery's,
    /// not an app the user installed.
    public static func helperURL(dataDirectory: String) -> URL {
        URL(fileURLWithPath: dataDirectory, isDirectory: true)
            .appendingPathComponent("web-links", isDirectory: true)
            .appendingPathComponent("\(helperName).app", isDirectory: true)
    }

    /// A scheme as a URI begins (RFC 3986), lowercase; nil for anything else.
    public static func scheme(of uri: String) -> String? {
        guard let colon = uri.firstIndex(of: ":") else { return nil }
        let scheme = uri[..<colon].lowercased()
        guard scheme.count >= 2, let first = scheme.first, first.isASCII, first.isLetter,
              scheme.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || "+-.".contains($0)) }),
              uri.index(after: colon) < uri.endIndex else { return nil }
        return scheme
    }

    /// A link short enough and free of control characters to hand a Windows
    /// program as one argument.
    public static func isDeliverable(uri: String) -> Bool {
        uri.utf8.count <= 4096 && !uri.unicodeScalars.contains { $0.properties.generalCategory == .control }
    }

    /// The schemes the helper declares now (its Info.plist).
    public static func declaredSchemes(dataDirectory: String) -> [String] {
        let plist = helperURL(dataDirectory: dataDirectory).appendingPathComponent("Contents/Info.plist")
        guard let dict = NSDictionary(contentsOf: plist),
              let types = dict["CFBundleURLTypes"] as? [[String: Any]] else { return [] }
        return types.flatMap { ($0["CFBundleURLSchemes"] as? [String]) ?? [] }.map { $0.lowercased() }.sorted()
    }

    /// The script the applet runs for each link: reach the shell through its
    /// discovery file (opening Exevery first when it is a real app and not
    /// running) and post the link. Shell-quoted values only.
    public static func handOffScript(dataDirectory: String, shellApp: URL?) -> String {
        let discovery = ShellBridgeDiscovery.fileURL(dataDirectory: dataDirectory).path
        let openShell = shellApp.map { "/usr/bin/open -g \(ShellShortcutLauncher.quote($0.path))" } ?? ":"
        return """
        #!/bin/sh
        # Exevery: hands a web link to the running Exevery, which opens it in
        # the Windows environment that registered its scheme.
        link="$1"
        file=\(ShellShortcutLauncher.quote(discovery))
        tries=0
        while [ ! -f "$file" ] && [ $tries -lt 30 ]; do
          [ $tries -eq 0 ] && \(openShell)
          tries=$((tries + 1)); sleep 1
        done
        [ -f "$file" ] || exit 1
        url=$(/usr/bin/plutil -extract url raw -o - "$file") || exit 1
        token=$(/usr/bin/plutil -extract token raw -o - "$file") || exit 1
        body=$(/usr/bin/printf '%s' "$link" | /usr/bin/sed 's/\\\\/\\\\\\\\/g; s/"/\\\\"/g')
        # The token goes through stdin, never the command line (ps shows that).
        /usr/bin/printf 'header = "Authorization: Bearer %s"\\nheader = "x-exevery-bridge-token: %s"\\n' "$token" "$token" |
          /usr/bin/curl -fsS -m 20 --config - -X POST -H "Content-Type: application/json" \\
            --data "{\\"uri\\":\\"$body\\"}" "$url/launcher-links/open" >/dev/null
        """
    }

    /// (Re)builds the helper declaring `schemes` and registers it with Launch
    /// Services. The applet's own script passes each link to `open-link.sh`.
    public static func buildHelper(dataDirectory: String, schemes: [String], shellApp: URL?) throws -> URL {
        let fm = FileManager.default
        let app = helperURL(dataDirectory: dataDirectory)
        let work = app.deletingLastPathComponent().appendingPathComponent(".build-\(UUID().uuidString).app")
        try fm.createDirectory(at: app.deletingLastPathComponent(), withIntermediateDirectories: true)
        let resources = work.appendingPathComponent("Contents/Resources", isDirectory: true)
        let source = """
        on open location theLink
            do shell script quoted form of (POSIX path of (path to me) & "Contents/Resources/open-link.sh") & " " & quoted form of theLink & " > /dev/null 2>&1 &"
        end open location
        on run
        end run
        """
        let scriptFile = app.deletingLastPathComponent().appendingPathComponent(".open-location-\(UUID().uuidString).applescript")
        try source.write(to: scriptFile, atomically: true, encoding: .utf8)
        defer { try? fm.removeItem(at: scriptFile) }
        guard run("/usr/bin/osacompile", ["-o", work.path, scriptFile.path]) else {
            try? fm.removeItem(at: work)
            throw CocoaError(.fileWriteUnknown)
        }
        let handOff = resources.appendingPathComponent("open-link.sh")
        try handOffScript(dataDirectory: dataDirectory, shellApp: shellApp).write(to: handOff, atomically: true, encoding: .utf8)
        try fm.setAttributes([.posixPermissions: 0o755], ofItemAtPath: handOff.path)
        let plistURL = work.appendingPathComponent("Contents/Info.plist")
        guard let plist = NSMutableDictionary(contentsOf: plistURL) else { throw CocoaError(.fileReadCorruptFile) }
        plist["CFBundleIdentifier"] = helperBundleIdentifier(dataDirectory: dataDirectory)
        plist["CFBundleName"] = helperName
        plist["LSUIElement"] = true
        plist["CFBundleURLTypes"] = [[
            "CFBundleURLName": "Windows app links",
            "CFBundleURLSchemes": Array(Set(schemes.map { $0.lowercased() })).sorted(),
        ]]
        guard plist.write(to: plistURL, atomically: true) else { throw CocoaError(.fileWriteUnknown) }
        // The Info.plist changed after osacompile signed it.
        _ = run("/usr/bin/codesign", ["--force", "--deep", "--sign", "-", work.path])
        if fm.fileExists(atPath: app.path) { try fm.removeItem(at: app) }
        try fm.moveItem(at: work, to: app)
        #if canImport(AppKit)
        LSRegisterURL(app as CFURL, true)
        #endif
        return app
    }

    @discardableResult
    static func run(_ tool: String, _ arguments: [String]) -> Bool {
        let process = Process()
        process.executableURL = URL(fileURLWithPath: tool)
        process.arguments = arguments
        process.standardOutput = FileHandle.nullDevice
        process.standardError = FileHandle.nullDevice
        do { try process.run() } catch { return false }
        process.waitUntilExit()
        return process.terminationStatus == 0
    }
}

extension ShellHTTPBridge {
    /// The links the user's Windows apps registered, and whether macOS opens
    /// each with Exevery. A launcher with several schemes gets one row.
    func webLinksPayload() -> [String: Any] {
        let response = proxyExeveryCore(
            args: ["container", "uri-schemes", "--data-dir", config.context.dataDirectory, "--json"],
            responseFormat: .json)
        let object = (try? JSONSerialization.jsonObject(with: response.body)) as? [String: Any]
        let helper = ShellWebLinks.helperURL(dataDirectory: config.context.dataDirectory)
            .resolvingSymlinksInPath().standardizedFileURL
        let declaredSchemes = Set(ShellWebLinks.declaredSchemes(dataDirectory: config.context.dataDirectory))
        var launcherSchemes: [String] = []
        let rows: [[String: Any]] = ((object?["schemes"] as? [[String: Any]]) ?? []).compactMap { row in
            guard let scheme = row["scheme"] as? String else { return nil }
            if ShellLauncherLinks.launcher(for: scheme) != nil {
                launcherSchemes.append(scheme)
                return nil
            }
            let instances = (row["instances"] as? [[String: Any]]) ?? []
            let handler = urlHandlerRegistry.currentHandler(forScheme: scheme)
            let helperIsDefault = handler.map { $0.resolvingSymlinksInPath().standardizedFileURL } == helper
            var out: [String: Any] = [
                "scheme": scheme,
                "apps": instances.compactMap { $0["display_name"] as? String },
                "instances": instances.map { item -> [String: Any] in
                    [
                        "instance_id": item["instance_id"] as? String ?? "",
                        "display_name": item["display_name"] as? String ?? "",
                        "handler_path": item["handler_path"] as? String ?? "",
                    ]
                },
                "handled_by_exevery": helperIsDefault && declaredSchemes.contains(scheme),
            ]
            if let handler, !helperIsDefault {
                out["handler_name"] = FileManager.default.displayName(atPath: handler.path)
                    .replacingOccurrences(of: ".app", with: "")
            }
            return out
        }
        return ["ok": true, "links": rows, "launcher_schemes": launcherSchemes]
    }

    func handleWebLinksGet() -> ShellHTTPResponse {
        jsonResponse(statusCode: 200, object: webLinksPayload())
    }

    /// Lets macOS open `scheme:` links with Exevery: the helper is rebuilt
    /// declaring it (with the ones already let) and made the scheme's app.
    /// Only on the user's request: another Mac app may own the scheme.
    func handleWebLinksClaim(scheme: String) -> ShellHTTPResponse {
        let normalized = scheme.lowercased()
        let offered = (webLinksPayload()["links"] as? [[String: Any]])?.compactMap { $0["scheme"] as? String } ?? []
        guard offered.contains(normalized) else {
            return errorResponse(statusCode: 400, code: "invalid_web_link", message: "No Windows app registered \(normalized): links.")
        }
        let data = config.context.dataDirectory
        let previousSchemes = ShellWebLinks.declaredSchemes(dataDirectory: data)
        let schemes = Array(Set(previousSchemes + [normalized])).sorted()
        let helper = ShellWebLinks.helperURL(dataDirectory: data).resolvingSymlinksInPath().standardizedFileURL
        func usesThisHelper(_ item: String) -> Bool {
            urlHandlerRegistry.currentHandler(forScheme: item)?.resolvingSymlinksInPath().standardizedFileURL == helper
        }
        let previousIdentifier = Bundle(url: helper)?.bundleIdentifier
        var claims = [normalized]
        if previousIdentifier != ShellWebLinks.helperBundleIdentifier(dataDirectory: data) {
            // A helper that an older version made can hold links too: keep them.
            claims += previousSchemes.filter { $0 != normalized && usesThisHelper($0) }
        }
        let app: URL
        do {
            app = try ShellWebLinks.buildHelper(dataDirectory: data, schemes: schemes, shellApp: shellAppBundleURL)
        } catch {
            return errorResponse(statusCode: 500, code: "web_link_helper_failed", message: "Exevery could not prepare its link helper.")
        }
        for item in claims {
            guard urlHandlerRegistry.makeDefault(appURL: app, forScheme: item), usesThisHelper(item) else {
                return errorResponse(statusCode: 409, code: "web_link_claim_failed", message: "macOS did not make this Exevery profile the app for \(item): links.")
            }
        }
        return jsonResponse(statusCode: 200, object: webLinksPayload())
    }
}
