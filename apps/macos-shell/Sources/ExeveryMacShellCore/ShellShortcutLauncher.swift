import Foundation

/// Where a running shell's bridge can be reached from outside the app. A Mac
/// shortcut (`~/Applications/<app>.app`) finds the shell here and asks it to
/// launch, so it gets the shell's settings, drive sync and error messages.
///
/// The file holds the bridge token, so it is written owner-only and removed
/// when the shell that wrote it quits.
/// when the shell that wrote it quits.
public enum ShellBridgeDiscovery {
    public static let fileName = "shell-bridge.json"

    public static func fileURL(dataDirectory: String) -> URL {
        URL(fileURLWithPath: dataDirectory, isDirectory: true).appendingPathComponent(fileName)
    }

    public static func write(
        dataDirectory: String,
        port: UInt16,
        token: String,
        pid: Int32 = ProcessInfo.processInfo.processIdentifier
    ) throws {
        let object: [String: Any] = [
            "url": "http://127.0.0.1:\(port)",
            "token": token,
            "pid": Int(pid),
        ]
        let data = try JSONSerialization.data(withJSONObject: object, options: [.sortedKeys])
        let fm = FileManager.default
        let target = fileURL(dataDirectory: dataDirectory)
        try fm.createDirectory(at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
        // Created owner-only and renamed into place, so the token is never
        // readable by anyone else even for a moment.
        let temp = target.deletingLastPathComponent()
            .appendingPathComponent(".\(fileName).\(pid).tmp")
        try? fm.removeItem(at: temp)
        guard fm.createFile(atPath: temp.path, contents: data, attributes: [.posixPermissions: 0o600]) else {
            throw CocoaError(.fileWriteUnknown)
        }
        if rename(temp.path, target.path) != 0 {
            try? fm.removeItem(at: temp)
            throw CocoaError(.fileWriteUnknown)
        }
    }

    /// Removes the file only if this process wrote it: a second shell on the
    /// same data directory must not lose its entry when the first one quits.
    public static func remove(
        dataDirectory: String,
        pid: Int32 = ProcessInfo.processInfo.processIdentifier
    ) {
        let url = fileURL(dataDirectory: dataDirectory)
        guard let data = try? Data(contentsOf: url),
              let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any],
              (object["pid"] as? NSNumber)?.int32Value == pid
        else { return }
        try? FileManager.default.removeItem(at: url)
    }
}

/// The script a Mac shortcut runs: reach the shell (opening it first when it
/// is a real app bundle), ask it to launch, and say why when that fails.
public enum ShellShortcutLauncher {
    public struct Messages: Equatable {
        public let notRunning: String
        public let noResponse: String
        public let launchFailed: String
    }

    /// Messages in the language the shell is set to, read when the shortcut is
    /// made. A shortcut is a file on disk, so it cannot follow a later change.
    public static func messages(locale: String) -> Messages {
        let tag = locale.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        func m(_ a: String, _ b: String, _ c: String) -> Messages {
            Messages(notRunning: a, noResponse: b, launchFailed: c)
        }
        if tag.hasPrefix("ko") {
            return m("Exevery가 실행 중이 아닙니다. Exevery를 연 뒤 다시 시도하세요.",
                     "Exevery가 응답하지 않습니다. Exevery를 연 뒤 다시 시도하세요.",
                     "앱을 실행하지 못했습니다.")
        }
        if tag.hasPrefix("ja") {
            return m("Exevery が起動していません。Exevery を開いてからもう一度お試しください。",
                     "Exevery が応答しません。Exevery を開いてからもう一度お試しください。",
                     "アプリを起動できませんでした。")
        }
        if tag.hasPrefix("zh-hant") || tag.hasPrefix("zh-tw") || tag.hasPrefix("zh-hk") {
            return m("Exevery 尚未執行。請開啟 Exevery 後再試一次。",
                     "Exevery 沒有回應。請開啟 Exevery 後再試一次。",
                     "無法啟動此 App。")
        }
        if tag.hasPrefix("zh") {
            return m("Exevery 未运行。请打开 Exevery 后重试。",
                     "Exevery 没有响应。请打开 Exevery 后重试。",
                     "无法启动此应用。")
        }
        if tag.hasPrefix("de") {
            return m("Exevery läuft nicht. Öffne Exevery und versuche es erneut.",
                     "Exevery antwortet nicht. Öffne Exevery und versuche es erneut.",
                     "Die App konnte nicht gestartet werden.")
        }
        if tag.hasPrefix("fr") {
            return m("Exevery n’est pas ouvert. Ouvrez Exevery puis réessayez.",
                     "Exevery ne répond pas. Ouvrez Exevery puis réessayez.",
                     "Impossible de lancer l’app.")
        }
        if tag.hasPrefix("es") {
            return m("Exevery no se está ejecutando. Abre Exevery e inténtalo de nuevo.",
                     "Exevery no responde. Abre Exevery e inténtalo de nuevo.",
                     "No se pudo iniciar la app.")
        }
        if tag.hasPrefix("pt") {
            return m("O Exevery não está em execução. Abra o Exevery e tente novamente.",
                     "O Exevery não está respondendo. Abra o Exevery e tente novamente.",
                     "Não foi possível iniciar o app.")
        }
        if tag.hasPrefix("ru") {
            return m("Exevery не запущен. Откройте Exevery и повторите попытку.",
                     "Exevery не отвечает. Откройте Exevery и повторите попытку.",
                     "Не удалось запустить приложение.")
        }
        return m("Exevery is not running. Open Exevery and try again.",
                 "Exevery is not responding. Open Exevery and try again.",
                 "The app could not be started.")
    }

    /// Use the same keys as the interface, even when macOS includes a region.
    public static func interfaceLocale(_ languages: [String]) -> String {
        for raw in languages {
            let parts = raw.trimmingCharacters(in: .whitespacesAndNewlines)
                .lowercased().replacingOccurrences(of: "_", with: "-").split(separator: "-")
            guard let language = parts.first else { continue }
            switch language {
            case "zh":
                let traditional = parts.contains("hant") || ["tw","hk","mo"].contains(parts.last!)
                return traditional ? "zh-Hant" : "zh-Hans"
            case "pt": return "pt-BR"
            case "en", "ko", "ja", "de", "fr", "es", "ru": return String(language)
            default: continue
            }
        }
        return "en"
    }

    /// The shell's chosen language, falling back to the system's order.
    public static func currentLocale() -> String {
        if let saved = ShellDataProfile.resolve()
            .resolveShellPreferenceString(forKey: ShellPreferenceStore.localeKey)?
            .trimmingCharacters(in: .whitespacesAndNewlines),
           !saved.isEmpty, saved.lowercased() != "auto" {
            return interfaceLocale([saved])
        }
        return interfaceLocale(Locale.preferredLanguages)
    }

    /// The running shell as something `open` can start, when it is one.
    /// A bare development executable cannot be reopened with its environment,
    /// so a shortcut made from one only works while that shell is running.
    public static func openableShellApp(bundleURL: URL = Bundle.main.bundleURL) -> String? {
        bundleURL.pathExtension == "app" ? bundleURL.path : nil
    }

    public static func script(
        discoveryPath: String,
        shellAppPath: String?,
        appTitle: String,
        instanceID: String,
        registrationID: String?,
        messages: Messages
    ) -> String {
        return """
        #!/bin/bash
        # Asks the running Exevery to launch this app. Generated; do not edit.
        DISCOVERY=\(quote(discoveryPath))
        SHELL_APP=\(quote(shellAppPath ?? ""))
        APP_TITLE=\(quote(appTitle))
        \(ShortcutReview.assignment(instanceID: instanceID, registrationID: registrationID))
        MSG_NOT_RUNNING=\(quote(messages.notRunning))
        MSG_NO_RESPONSE=\(quote(messages.noResponse))
        MSG_LAUNCH_FAILED=\(quote(messages.launchFailed))

        alert() {
          /usr/bin/osascript - "$APP_TITLE" "$1" >/dev/null 2>&1 <<'OSA'
        on run argv
          display alert (item 1 of argv) message (item 2 of argv) as critical
        end run
        OSA
          exit 1
        }
        field() { /usr/bin/plutil -extract "$1" raw -o - "$2" 2>/dev/null; }
        shell_alive() {
          [ -r "$DISCOVERY" ] || return 1
          local pid
          pid="$(field pid "$DISCOVERY")" || return 1
          [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null
        }

        if ! shell_alive; then
          if [ -z "$SHELL_APP" ] || [ ! -d "$SHELL_APP" ]; then alert "$MSG_NOT_RUNNING"; fi
          /usr/bin/open "$SHELL_APP" || alert "$MSG_NOT_RUNNING"
          for _ in $(seq 1 120); do shell_alive && break; sleep 0.5; done
          shell_alive || alert "$MSG_NO_RESPONSE"
        fi

        URL="$(field url "$DISCOVERY")"
        TOKEN="$(field token "$DISCOVERY")"
        [ -n "$URL" ] && [ -n "$TOKEN" ] || alert "$MSG_NO_RESPONSE"
        OUT="$(/usr/bin/mktemp -t exevery-shortcut)" || exit 1
        trap 'rm -f "$OUT"' EXIT
        # The token goes in through stdin so it never shows up in `ps`.
        CODE="$(printf 'header = "Authorization: Bearer %s"\\nheader = "x-exevery-bridge-token: %s"\\n' "$TOKEN" "$TOKEN" |
          /usr/bin/curl -sS --config - -o "$OUT" -w '%{http_code}' -X POST \\
            -H 'content-type: application/json' -H 'accept: application/json' \\
            --data "$BODY" "$URL/containers/launch-metal")" || alert "$MSG_NO_RESPONSE"
        case "$CODE" in 2??) exit 0 ;; esac
        DETAIL="$(field error.message "$OUT")"
        if [ -n "$DETAIL" ]; then alert "$MSG_LAUNCH_FAILED"$'\\n\\n'"$DETAIL"; fi
        alert "$MSG_LAUNCH_FAILED"
        """
    }

    /// A single-quoted shell word.
    public static func quote(_ value: String) -> String {
        "'" + value.replacingOccurrences(of: "'", with: "'\\''") + "'"
    }
}
