import AppKit
import UniformTypeIdentifiers

/// Policies also cover saved recipes that predate publisher declarations.
/// A recipe can request a browser handoff, but cannot clear a required one.
struct InstallerPolicy: Decodable, Sendable {
    let hosts: [String]
    let terms: String
    let localizedTerms: [String: String]?
    let page: String?
    let instructions: [String: String]?
    let existingFile: Bool?

    private static let policies: [String: InstallerPolicy] = {
        let data = Data(PackageResources.installerPolicies_json)
        return try! JSONDecoder().decode([String: InstallerPolicy].self, from: data)
    }()

    static func termsLink(_ address: String, language: String) -> String {
        guard let policy = policies.values.first(where: { $0.terms == address }),
              let link = policy.localizedTerms?[language],
              let host = RecipeDownload.host(address), RecipeDownload.host(link) == host else { return address }
        return link
    }

    static func known(_ address: String) -> InstallerPolicy? {
        guard let host = RecipeDownload.host(address) else { return nil }
        return policies.values.first { $0.hosts.contains(host) || $0.page == address }
    }
}

@MainActor enum InstallerCopy {
    static let text = [
        "ko": ["약관", "약관에 동의하는 경우에만 계속하세요. 설치기에서 요청하는 동의는 직접 진행하세요.", "다운로드 페이지 열기", "브라우저에서 약관과 다운로드 조건을 확인한 뒤 Windows 설치 파일을 받아 주세요.", "여기에 파일을 놓거나 선택하세요", "파일 선택…", "설치", "설치 파일 하나를 선택하세요.", "계속"],
        "ja": ["利用規約", "規約に同意する場合のみ続行し、インストーラでの同意はご自身で行ってください。", "ダウンロードページを開く", "ブラウザで規約と条件を確認して Windows 用のファイルを入手してください。", "ファイルをドロップまたは選択", "ファイルを選択…", "インストール", "インストーラを1つ選択してください。", "続ける"],
        "zh-Hans": ["条款", "仅在同意条款时继续。请亲自在安装程序中确认协议。", "打开下载页面", "在浏览器中查看条款和下载条件，然后下载 Windows 安装文件。", "拖放或选择文件", "选择文件…", "安装", "请选择一个安装文件。", "继续"],
        "zh-Hant": ["條款", "僅在同意條款時繼續。請親自在安裝程式中確認協議。", "開啟下載頁面", "在瀏覽器中查看條款和下載條件，再下載 Windows 安裝檔。", "拖放或選取檔案", "選取檔案…", "安裝", "請選取一個安裝檔。", "繼續"],
        "de": ["Bedingungen", "Nur fortfahren, wenn du zustimmst. Bestätige die Bedingungen im Installer selbst.", "Downloadseite öffnen", "Prüfe die Bedingungen im Browser und lade den Windows-Installer herunter.", "Datei hier ablegen oder auswählen", "Datei wählen…", "Installieren", "Wähle eine Installationsdatei.", "Weiter"],
        "fr": ["Conditions", "Continuez uniquement si vous acceptez les conditions. Confirmez vous-même dans le programme d’installation.", "Ouvrir la page de téléchargement", "Consultez les conditions dans le navigateur et téléchargez le fichier pour Windows.", "Déposez ou choisissez un fichier", "Choisir…", "Installer", "Sélectionnez un seul fichier d’installation.", "Continuer"],
        "es": ["Condiciones", "Continúa solo si aceptas las condiciones. Confirma personalmente lo que solicite el instalador.", "Abrir página de descarga", "Revisa las condiciones en el navegador y descarga el instalador para Windows.", "Arrastra o elige un archivo", "Elegir archivo…", "Instalar", "Elige un solo instalador.", "Continuar"],
        "pt-BR": ["Termos", "Continue apenas se concordar com os termos. Confirme pessoalmente no instalador.", "Abrir página de download", "Confira as condições no navegador e baixe o instalador para Windows.", "Solte ou escolha um arquivo", "Escolher arquivo…", "Instalar", "Escolha um único instalador.", "Continuar"],
        "ru": ["Условия", "Продолжайте, только если согласны с условиями. Подтвердите их в установщике лично.", "Открыть страницу загрузки", "Проверьте условия в браузере и скачайте установщик для Windows.", "Перетащите или выберите файл", "Выбрать файл…", "Установить", "Выберите один файл установки.", "Продолжить"],
        "en": ["Terms", "Continue only if you agree to the terms. Review any prompts in the installer yourself.", "Open download page", "Review the terms and download conditions in your browser, then download the Windows installer.", "Drop a file here or choose one", "Choose file…", "Install", "Choose a single installer.", "Continue"]
    ]
    // The page sends its resolved interface language separately from the Windows locale.
    @TaskLocal private static var reviewLanguage: String?
    static var language: String { reviewLanguage ?? ShellShortcutLauncher.currentLocale() }
    static var labels: [String] { text[language] ?? text["en"]! }

    static func withLanguage<T>(_ requested: String?, _ body: () throws -> T) rethrows -> T {
        let tag = requested.flatMap { text[$0] == nil ? nil : $0 } ?? ShellShortcutLauncher.currentLocale()
        return try $reviewLanguage.withValue(tag, operation: body)
    }

    static func hint(for page: String?) -> String {
        let instructions = page.flatMap(InstallerPolicy.known)?.instructions
        return instructions?[language] ?? instructions?["en"] ?? labels[page == nil ? 1 : 3]
    }

    static func notice(_ panel: ReviewPanel, terms: String?, page: String? = nil) {
        let group = NSStackView()
        group.orientation = .vertical
        group.alignment = .leading
        group.spacing = 6
        let policy = page.flatMap(InstallerPolicy.known)
        let message = hint(for: page)
        let hint = NSTextField(wrappingLabelWithString: message)
        hint.preferredMaxLayoutWidth = 464
        hint.textColor = ReviewStyle.muted
        group.addArrangedSubview(hint)
        func link(_ address: String, _ title: String) {
            guard let host = RecipeDownload.host(address), let url = URL(string: address) else { return }
            let button = InstallerLink(title: title + " ↗  " + host, target: nil, action: nil)
            button.destination = url
            button.target = button
            button.action = #selector(InstallerLink.open)
            button.toolTip = address
            button.bezelStyle = .inline
            button.lineBreakMode = .byTruncatingMiddle
            button.widthAnchor.constraint(lessThanOrEqualToConstant: 464).isActive = true
            group.addArrangedSubview(button)
        }
        if let page, policy?.existingFile != true { link(page, labels[2]) }
        if let terms, terms != page { link(InstallerPolicy.termsLink(terms, language: language), labels[0]) }
        panel.addRow(group)
    }
}

@MainActor private final class InstallerLink: NSButton {
    var destination: URL?
    @objc func open() {
        if let destination { NSWorkspace.shared.open(destination) }
    }
}

/// Never claim ownership of a file picked from Finder or the browser.
@MainActor final class InstallerDrop: NSView {
    private let label = NSTextField(labelWithString: InstallerCopy.labels[4])
    private let invalidFile = InstallerCopy.labels[7]
    private let ext: String
    private(set) var selected: URL?
    weak var next: NSButton?

    init(filename: String) {
        ext = URL(fileURLWithPath: filename).pathExtension.lowercased()
        super.init(frame: .zero)
        wantsLayer = true
        layer?.cornerRadius = 10
        layer?.borderWidth = 1
        label.lineBreakMode = .byTruncatingMiddle
        label.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        let pick = NSButton(title: InstallerCopy.labels[5], target: self, action: #selector(browse))
        pick.setContentCompressionResistancePriority(.required, for: .horizontal)
        let row = NSStackView(views: [label, pick])
        row.translatesAutoresizingMaskIntoConstraints = false
        addSubview(row)
        NSLayoutConstraint.activate([
            row.leadingAnchor.constraint(equalTo: leadingAnchor, constant: 12),
            row.trailingAnchor.constraint(equalTo: trailingAnchor, constant: -12),
            row.centerYAnchor.constraint(equalTo: centerYAnchor),
            heightAnchor.constraint(equalToConstant: 60)
        ])
        registerForDraggedTypes([.fileURL])
        highlight(false)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    static func accepted(_ urls: [URL], ext: String) -> URL? {
        guard urls.count == 1, let url = urls.first, url.isFileURL, ["exe", "msi"].contains(ext),
              url.pathExtension.lowercased() == ext, url.host == nil || url.host == "" || url.host == "localhost",
              let info = try? url.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey]),
              info.isRegularFile == true, info.isSymbolicLink == false else { return nil }
        return url
    }

    @objc private func browse() {
        let picker = NSOpenPanel()
        picker.allowsMultipleSelection = false
        picker.canChooseDirectories = false
        picker.resolvesAliases = false
        picker.directoryURL = FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask).first
        if let type = UTType(filenameExtension: ext) { picker.allowedContentTypes = [type] }
        if picker.runModal() == .OK { _ = receive(picker.urls) }
    }

    private func highlight(_ active: Bool) {
        layer?.borderColor = (active ? ReviewStyle.primary : ReviewStyle.muted.withAlphaComponent(0.4)).cgColor
    }
    override func draggingEntered(_ sender: NSDraggingInfo) -> NSDragOperation {
        highlight(true)
        return .copy
    }
    override func draggingExited(_ sender: NSDraggingInfo?) { highlight(false) }
    override func performDragOperation(_ sender: NSDraggingInfo) -> Bool {
        highlight(false)
        let files = sender.draggingPasteboard.readObjects(forClasses: [NSURL.self],
            options: [.urlReadingFileURLsOnly: true]) as? [URL] ?? []
        return receive(files)
    }
    func receive(_ files: [URL]) -> Bool {
        selected = Self.accepted(files, ext: ext)
        next?.isEnabled = selected != nil
        label.stringValue = selected?.lastPathComponent ?? invalidFile + " (." + ext + ")"
        label.toolTip = selected?.path
        label.textColor = selected == nil ? .systemRed : ReviewStyle.text
        return selected != nil
    }
}
