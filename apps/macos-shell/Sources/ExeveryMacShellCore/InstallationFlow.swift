import AppKit

/// Hold each reviewed download until the core has staged its own verified copy.
final class InstallationFlow {
    private var files: [RecipeDownload.File] = []
    private let manifest: URL
    var arguments: [String] { ["--installation-flow", manifest.path] }

    deinit {
        files.forEach { $0.remove() }
        try? FileManager.default.removeItem(at: manifest)
    }

    enum Failure: Error { case invalid, cancelled, checksum }

    init(_ value: Any, folder: Bool,
         fetch: (RecipeDownload, String, Int, Int) throws -> RecipeDownload.File? = InstallationFlow.fetch) throws {
        guard let plan = value as? [String:Any],
              let script = plan["script"] as? String, !script.isEmpty, script.utf8.count <= 8192,
              let rows = plan["packages"] as? [[String:String]], rows.count <= 8,
              !folder || rows.isEmpty else { throw Failure.invalid }
        var seen = Set<String>()
        let packages = try rows.map { row -> (RecipeDownload,String) in
            guard let digest = row["sha256"], TemplateInstaller.isDigest(digest),
                  let name = row["filename"], seen.insert(name.lowercased()).inserted else { throw Failure.invalid }
            return (try RecipeDownload(row),digest)
        }
        let url = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        var downloads: [RecipeDownload.File] = []
        do {
            for (index, package) in packages.enumerated() {
                guard let file = try fetch(package.0, package.1, index+1, packages.count) else { throw Failure.cancelled }
                downloads.append(file)
                guard try TemplateInstaller.checksum(path:file.url.path) == package.1 else { throw Failure.checksum }
            }
            let list = rows.map { ["filename":$0["filename"]!, "sha256":$0["sha256"]!] }
            let payload: [String:Any] = ["flow":["script":script, "packages":list] as [String:Any],
                                          "files":downloads.map { $0.url.path }]
            let data = try JSONSerialization.data(withJSONObject:payload)
            try data.write(to:url,options:.withoutOverwriting)
        } catch {
            downloads.forEach { $0.remove() }
            throw error
        }
        files = downloads
        manifest = url
    }

    private static func fetch(_ request: RecipeDownload, digest: String, index: Int, count: Int) throws -> RecipeDownload.File? {
        @MainActor func choose() throws -> RecipeDownload.File? {
            let review: RecipeDownload.InitialReview = { file,address,location,_,_,cancel in
                let action = [
                    "ko":"먼저 다운로드하고 설치", "ja":"先にダウンロードしてインストール",
                    "zh-Hans":"先下载并安装", "zh-Hant":"先下載並安裝", "de":"Zuerst laden und installieren",
                    "fr":"Télécharger et installer d’abord", "es":"Descargar e instalar primero",
                    "pt-BR":"Baixar e instalar primeiro", "ru":"Сначала скачать и установить"
                ][ShellShortcutLauncher.currentLocale()] ?? "Download and install first"
                let panel = ReviewPanel(symbol:"shippingbox",source:"Exevery · " + (RecipeDownload.host(address) ?? ""),
                    title:"\(index)/\(count) · \(file)",details:address + "\n\nSHA-256 · " + digest,cancel:cancel)
                panel.addRow(location)
                return panel.confirm(action) ? .download : .cancel
            }
            return try request.interactive(initial:review,redirect:review)
        }
        if Thread.isMainThread { return try MainActor.assumeIsolated { try choose() } }
        return try DispatchQueue.main.sync { try choose() }
    }
}
