import AppKit
import ExeveryMacShellCore

/// Someone who double-clicks the app inside its disk image is offered to install
/// it: run from there, it works only until the disk image is ejected, and
/// shortcuts and launcher links made meanwhile stop opening.
@MainActor
enum InstallerDiskPrompt {
    private static let movedArgument = "--moved-from-installer"
    /// Where to put the copy instead of the Mac's Applications folder.
    private static let folderOverride = ProcessInfo.processInfo.environment["EXEVERY_APPLICATIONS_DIR"]

    /// True when the installed copy has been started and this one is done.
    static func offerToInstall() -> Bool {
        let bundle = Bundle.main.bundleURL
        guard let identifier = Bundle.main.bundleIdentifier else { return false }
        if ProcessInfo.processInfo.arguments.contains(movedArgument) {
            ejectInstaller(appName: bundle.lastPathComponent, identifier: identifier)
            return false
        }
        let readOnly = (try? bundle.resourceValues(forKeys: [.volumeIsReadOnlyKey]))?.volumeIsReadOnly ?? false
        guard ShellInstallerDisk.isRunningFromInstaller(bundleURL: bundle, volumeIsReadOnly: readOnly),
              folderOverride != nil || !ShellDataProfile.resolve().isExplicitDataDirectoryOverride else { return false }

        NSApp.activate(ignoringOtherApps: true)
        let text = strings(ShellLocalization.current)
        let alert = NSAlert()
        alert.messageText = text.title
        alert.informativeText = text.body + "\n\n" + bundle.path
        alert.addButton(withTitle: text.move)
        alert.addButton(withTitle: text.later).keyEquivalent = "\u{1b}"
        guard alert.runModal() == .alertFirstButtonReturn else { return false }

        guard let installed = install(bundle, identifier: identifier) else {
            let failure = NSAlert()
            failure.alertStyle = .warning
            failure.messageText = text.failed
            failure.informativeText = destinations.map { $0.appendingPathComponent(bundle.lastPathComponent).path }.joined(separator: "\n")
            failure.runModal()
            return false
        }
        let configuration = NSWorkspace.OpenConfiguration()
        configuration.createsNewApplicationInstance = true
        configuration.arguments = [movedArgument]
        configuration.environment = ProcessInfo.processInfo.environment
        NSWorkspace.shared.openApplication(at: installed, configuration: configuration) { _, _ in
            DispatchQueue.main.async { NSApp.terminate(nil) }
        }
        return true
    }

    /// `/Applications`, or the user's own folder on a Mac where they may not
    /// change that one.
    private static var destinations: [URL] {
        folderOverride.map { [URL(fileURLWithPath: $0, isDirectory: true)] } ?? [
            URL(fileURLWithPath: "/Applications", isDirectory: true),
            FileManager.default.homeDirectoryForCurrentUser.appendingPathComponent("Applications", isDirectory: true),
        ]
    }

    private static func install(_ bundle: URL, identifier: String) -> URL? {
        for folder in destinations {
            do {
                return try ShellInstallerDisk.install(bundle: bundle, into: folder, bundleIdentifier: identifier)
            } catch {
                NSLog("EXEVERY_INSTALL_FROM_DISK_IMAGE failed for \(folder.path): \(error)")
            }
        }
        return nil
    }

    /// The copy that started this one is still closing, so the first try can
    /// find the disk image in use.
    private static func ejectInstaller(appName: String, identifier: String, triesLeft: Int = 5) {
        DispatchQueue.main.asyncAfter(deadline: .now() + 2) {
            let volumes = ShellInstallerDisk.installerVolumes(appName: appName, bundleIdentifier: identifier)
            let left = volumes.filter { (try? NSWorkspace.shared.unmountAndEjectDevice(at: $0)) == nil }
            if !left.isEmpty, triesLeft > 1 {
                ejectInstaller(appName: appName, identifier: identifier, triesLeft: triesLeft - 1)
            }
        }
    }

    private struct Strings { let title, body, move, later, failed: String }

    private static func strings(_ locale: ShellLocale) -> Strings {
        let app = ShellBranding.productName
        switch locale {
        case .en: return Strings(title: "Move \(app) to the Applications folder?", body: "\(app) is open from its disk image. It will be moved and opened again.", move: "Move", later: "Not Now", failed: "\(app) could not be moved. Drag it to the Applications folder in Finder.")
        case .ko: return Strings(title: "\(app)를 응용 프로그램 폴더로 옮길까요?", body: "지금 디스크 이미지에서 열려 있습니다. 옮긴 뒤 다시 엽니다.", move: "옮기기", later: "나중에", failed: "옮기지 못했습니다. Finder에서 \(app)를 응용 프로그램 폴더로 드래그하세요.")
        case .ja: return Strings(title: "\(app) をアプリケーションフォルダに移動しますか？", body: "現在ディスクイメージから開いています。移動してから開き直します。", move: "移動", later: "あとで", failed: "移動できませんでした。Finder で \(app) をアプリケーションフォルダにドラッグしてください。")
        case .zhHans: return Strings(title: "要将 \(app) 移到“应用程序”文件夹吗？", body: "它正从磁盘映像中运行。移动后会重新打开。", move: "移动", later: "以后", failed: "无法移动。请在访达中将 \(app) 拖到“应用程序”文件夹。")
        case .zhHant: return Strings(title: "要將 \(app) 移到「應用程式」檔案夾嗎？", body: "它正從磁碟映像檔中執行。移動後會重新打開。", move: "移動", later: "稍後", failed: "無法移動。請在 Finder 中將 \(app) 拖到「應用程式」檔案夾。")
        case .de: return Strings(title: "\(app) in den Ordner „Programme“ bewegen?", body: "\(app) läuft vom Image. Es wird bewegt und neu geöffnet.", move: "Bewegen", later: "Nicht jetzt", failed: "\(app) konnte nicht bewegt werden. Ziehe es im Finder in den Ordner „Programme“.")
        case .fr: return Strings(title: "Déplacer \(app) dans le dossier Applications ?", body: "\(app) est ouvert depuis son image disque. Il sera déplacé puis rouvert.", move: "Déplacer", later: "Plus tard", failed: "Impossible de déplacer \(app). Glissez-le dans le dossier Applications depuis le Finder.")
        case .es: return Strings(title: "¿Mover \(app) a la carpeta Aplicaciones?", body: "\(app) está abierto desde su imagen de disco. Se moverá y se abrirá de nuevo.", move: "Mover", later: "Ahora no", failed: "No se pudo mover \(app). Arrástralo a la carpeta Aplicaciones en el Finder.")
        case .ptBR: return Strings(title: "Mover o \(app) para a pasta Aplicativos?", body: "O \(app) está aberto a partir da imagem de disco. Ele será movido e aberto novamente.", move: "Mover", later: "Agora não", failed: "Não foi possível mover o \(app). Arraste-o para a pasta Aplicativos no Finder.")
        case .ru: return Strings(title: "Переместить \(app) в папку «Программы»?", body: "\(app) запущен с образа диска. Он будет перемещён и открыт снова.", move: "Переместить", later: "Не сейчас", failed: "Не удалось переместить \(app). Перетащите его в папку «Программы» в Finder.")
        }
    }
}
