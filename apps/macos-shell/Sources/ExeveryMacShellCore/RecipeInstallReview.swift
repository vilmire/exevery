import AppKit

/// Only the native panel can approve running the file. The web UI supplies
/// choices, never the decision or the download address.
struct RecipeInstallReview: Decodable, Sendable {
    struct Option: Decodable, Sendable {
        let id: String
        let label: String
    }
    let name, nameLabel, libraryLabel, languageLabel: String
    let libraries, languages: [Option]
    let locale: String
    let uiLanguage: String?
    struct SignIn: Decodable, Sendable {
        let id, label, note: String
    }
    let signIn: SignIn?
    let startLabel, shortcutLabel, driveLabel, scanFolderNotice: String?
    let start, shortcut: Bool

    struct Selection: Sendable {
        let name, library, locale: String
        let start, shortcut, drives, install: Bool
        let scanFolderNotice: String?
        var signInID: String?
        var trustSignIn = false
        var fields: [String:Any] {
            var result: [String:Any] = ["name":name, "library":library, "locale":locale, "start":start, "shortcut":shortcut,
             "drives":drives, "install":install]
            result["scanFolderNotice"] = scanFolderNotice
            if let signInID {
                result["signInID"] = signInID
                result["trustSignIn"] = trustSignIn
            }
            return result
        }
    }

    static func decode(_ input: Any?) -> Self? {
        guard let object = input as? [String:Any], let data = try? JSONSerialization.data(withJSONObject:object),
              let review = try? JSONDecoder().decode(Self.self,from:data),
              review.libraries.first?.id == "", !review.languages.isEmpty,
              review.languages.contains(where:{ $0.id == review.locale }),
              review.libraries.count <= 128, review.languages.count <= 128 else { return nil }
        return review
    }

    @MainActor final class Panel {
        let options: RecipeInstallReview
        var selection: Selection?
        let terms: String?
        init(_ options: RecipeInstallReview, terms: String? = nil) {
            self.options = options
            self.terms = terms
        }

        static var labels: [String] {
            [
                "ko":["다운로드 및 설치","설치 전에 세부 설정 확인","신뢰하는 출처인 경우에만 설치하세요."],
                "ja":["ダウンロードしてインストール","インストール前に詳細設定を確認","信頼できる配布元の場合のみインストールしてください。"],
                "zh-Hans":["下载并安装","安装前查看详细设置","仅安装来自可信来源的文件。"],
                "zh-Hant":["下載並安裝","安裝前檢視詳細設定","僅安裝來自可信來源的檔案。"],
                "de":["Laden und installieren","Vor der Installation Einstellungen prüfen","Nur aus vertrauenswürdigen Quellen installieren."],
                "fr":["Télécharger et installer","Vérifier les options avant l’installation","Installez uniquement depuis une source fiable."],
                "es":["Descargar e instalar","Revisar opciones antes de instalar","Instala solo desde fuentes de confianza."],
                "pt-BR":["Baixar e instalar","Revisar opções antes de instalar","Instale apenas de fontes confiáveis."],
                "ru":["Скачать и установить","Проверить параметры перед установкой","Устанавливайте только из надёжных источников."]
            ][InstallerCopy.language] ?? ["Download and install","Review advanced options before installing","Only install from a source you trust."]
        }

        func show(_ file:String, _ address:String, _ location:NSView, _ download:String,
                  _ local:String, _ cancel:String) -> RecipeDownload.Choice {
            let labels = Self.labels
            let details = [address, options.scanFolderNotice].compactMap { $0 }.joined(separator:"\n\n")
            let panel = ReviewPanel(symbol:"shippingbox", source:"Exevery · " + (RecipeDownload.host(address) ?? ""),
                                    title:file,details:details,cancel:cancel)
            let drop = location as? InstallerDrop
            let link = InstallerPolicy.known(address)?.terms ?? terms
            if drop != nil || link != nil {
                InstallerCopy.notice(panel,terms:link,page:drop == nil ? nil : address)
            }
            panel.addRow(location)
            let fields = NSStackView()
            fields.orientation = .vertical
            fields.alignment = .leading
            fields.spacing = 9
            func field(_ label:String, _ input:NSControl) {
                let caption = NSTextField(labelWithString:label)
                caption.lineBreakMode = .byTruncatingTail
                caption.toolTip = label
                caption.widthAnchor.constraint(equalToConstant:150).isActive = true
                input.setAccessibilityLabel(label)
                input.setContentCompressionResistancePriority(.defaultLow,for:.horizontal)
                input.widthAnchor.constraint(equalToConstant:304).isActive = true
                let row = NSStackView(views:[caption,input])
                row.spacing = 10
                fields.addArrangedSubview(row)
            }
            func menu(_ label:String, _ options:[Option], _ selected:String) -> NSPopUpButton {
                let input = NSPopUpButton()
                for option in options {
                    let item = NSMenuItem(title:option.label,action:nil,keyEquivalent:"")
                    item.representedObject = option.id
                    input.menu?.addItem(item)
                    if option.id == selected { input.select(item) }
                }
                field(label,input)
                return input
            }
            let name = NSTextField(string:selection?.name ?? options.name)
            field(options.nameLabel,name)
            let disk = menu(options.libraryLabel,options.libraries,selection?.library ?? "")
            let language = menu(options.languageLabel,options.languages,selection?.locale ?? options.locale)
            panel.addRow(fields)
            let switches = NSStackView()
            switches.orientation = .vertical
            switches.spacing = 6
            func toggle(_ title:String, _ enabled:Bool) -> NSSwitch {
                let row = RecipeSwitchRow(title,enabled:enabled,width:464)
                switches.addArrangedSubview(row)
                return row.control
            }
            let start = options.startLabel.map { toggle($0,selection?.start ?? options.start) }
            let shortcut = options.shortcutLabel.map { toggle($0,selection?.shortcut ?? options.shortcut) }
            let drives = options.driveLabel.map { toggle($0,selection?.drives ?? false) }
            let signIn = options.signIn.flatMap { info -> NSSwitch? in
                guard let template = ShellLauncherCertificates.template(id: info.id) else { return nil }
                let control = toggle(info.label, selection?.trustSignIn ?? false)
                let hint = NSTextField(wrappingLabelWithString: template.hostname + " · " + info.note)
                hint.preferredMaxLayoutWidth = 464
                hint.textColor = ReviewStyle.muted
                hint.font = .systemFont(ofSize: 12)
                switches.addArrangedSubview(hint)
                return control
            }
            let advanced = toggle(labels[1],selection?.install == false)
            panel.addRow(switches)
            let note = NSTextField(wrappingLabelWithString:labels[2])
            note.textColor = ReviewStyle.muted
            panel.addRow(note)
            if drop == nil { panel.action(local,code:2) }
            let primary = drop == nil ? labels[0] : InstallerCopy.labels[6]
            let action = panel.action(primary,code:1)
            drop?.next = action
            action.isEnabled = drop == nil
            let next = drop == nil ? download : InstallerCopy.labels[8]
            let update = { action.title = advanced.state == .on ? next : primary }
            update()
            let handler = Action(update)
            advanced.target = handler
            advanced.action = #selector(Action.run)
            let result = withExtendedLifetime(handler) { panel.present() }
            if result == 2 { selection = nil; return .local }
            guard result == 1, let library = disk.selectedItem?.representedObject as? String,
                  let locale = language.selectedItem?.representedObject as? String else { return .cancel }
            let title = name.stringValue.trimmingCharacters(in:.whitespacesAndNewlines)
            selection = Selection(name:title.isEmpty ? options.name : String(title.prefix(70)),
                                  library:library,locale:locale,start:start?.state == .on,
                                  shortcut:shortcut?.state == .on,
                                  drives:drives?.state == .on,install:advanced.state != .on,
                                  scanFolderNotice:options.scanFolderNotice,
                                  signInID:signIn == nil ? nil : options.signIn?.id,trustSignIn:signIn?.state == .on)
            return drop == nil ? .download : .local
        }
        @MainActor private final class Action: NSObject {
            let block: () -> Void
            init(_ block: @escaping () -> Void) { self.block = block }
            @objc func run() { block() }
        }
    }
}
