import AppKit
import Darwin

/// A recipe suggests one installer. Only a native choice can turn that
/// suggestion into a request. Each new origin needs its own decision.
public struct RecipeDownload: Sendable {
    public struct Failure: Error {
        public let code: String
        init(_ code: String) { self.code = code }
    }
    public enum Choice: Sendable { case cancel, local, download }
    public typealias Review = (_ file: String, _ address: String, _ failed: Bool) -> Choice
    public typealias Fetch = (_ address: String, _ destination: URL) throws -> String?
    public struct File: Sendable {
        public let url: URL
        public let addresses: [String]
        public func remove() { try? FileManager.default.removeItem(at: url.deletingLastPathComponent()) }
    }
    /// Keep only files issued by this bridge. A user-selected path never
    /// authorizes deleting anything from the user's Downloads folder.
    final class PendingFiles {
        private let lock = NSLock()
        private var files: [String: File] = [:]

        func hold(_ file: File) {
            lock.withLock { files[file.url.path] = file }
        }

        func consumed(_ path: String) {
            let file = lock.withLock { files.removeValue(forKey: path) }
            file?.remove()
        }

        deinit {
            for file in files.values { file.remove() }
        }
    }
    let filename, address: String
    public let page: String?
    public let terms: String?

    // The local file stays in its original location. The installer stage
    // takes a separate checked copy, never a temporary download handle.
    @MainActor public func pickFromPage() -> URL? {
        guard let page else { return nil }
        let panel = ReviewPanel(symbol:"safari",source:"Exevery · " + (Self.host(page) ?? ""),
                                title:filename,details:page,cancel:Self.cancel)
        InstallerCopy.notice(panel,terms:terms,page:page)
        let drop = InstallerDrop(filename:filename)
        panel.addRow(drop)
        let next = panel.action(InstallerCopy.labels[8],code:1)
        next.isEnabled = false
        drop.next = next
        return panel.present() == 1 ? drop.selected : nil
    }

    public init(_ value: [String:Any]) throws {
        guard let name = value["filename"] as? String,
              name.range(of: #"^[\p{L}\p{N}_()+-][\p{L}\p{M}\p{N}_ .()+-]{0,119}\.(?i:exe|msi)\z"#,options:.regularExpression) != nil,
              name.utf8.count <= 255,
              let url = value["url"] as? String, Self.host(url) != nil else {
            throw Failure("invalid_installer_source")
        }
        let known = InstallerPolicy.known(url)
        let requested = value["pageOnly"] as? Bool ?? false
        let declared = value["terms"] as? String
        guard value["pageOnly"] == nil || value["pageOnly"] is Bool,
              value["terms"] == nil || declared.flatMap(Self.host) != nil,
              requested || URL(string:url)?.path != "/" else { throw Failure("invalid_installer_source") }
        filename = name
        address = url
        terms = known?.terms ?? declared
        page = known?.page ?? (requested ? url : nil)
    }

    public static func host(_ address: String) -> String? {
        guard address.utf8.count <= 2048, address.utf8.allSatisfy({ $0 > 32 && $0 < 127 }),
              !address.contains("\\"), !address.contains("\""), !address.contains("#"),
              address.range(of: #"^https://(?:[a-zA-Z0-9][a-zA-Z0-9-]{0,62}\.)+[a-zA-Z]{2,63}(?::443)?/(?:[^/]|$)"#,options:.regularExpression) != nil,
              let url = URL(string:address), let host = url.host?.lowercased(), !host.hasSuffix(".local")
        else { return nil }
        return host
    }

    /// Only redirects covered by the original review may share its approval.
    public static func reviewAddresses(_ addresses: [String]) -> [String] {
        guard let first = addresses.first else { return [] }
        var result = [first]
        for (previous, next) in zip(addresses,addresses.dropFirst()) {
            if !covered(previous,next) { result.append(next) }
        }
        return result
    }
    private static func covered(_ previous:String, _ next:String) -> Bool {
        guard let target = host(next) else { return false }
        return host(previous) == target
    }

    public func select(review: Review, allowSameOrigin: Bool = false, check: () throws -> Void = {}, fetch: Fetch = Self.fetch) throws -> File? {
        guard page == nil else { throw Failure("installer_page_required") }
        var visited = [String]()
        var current = address
        while true {
            guard InstallerPolicy.known(current)?.page == nil else { throw Failure("installer_page_required") }
            let covered = visited.last.map { Self.covered($0,current) } ?? false
            if !allowSameOrigin || !covered {
                switch review(filename,current,false) {
                case .cancel: throw Failure("not_approved")
                case .local: return nil
                case .download: break
                }
            }
            try check()
            visited.append(current)
            let directory = FileManager.default.temporaryDirectory.appendingPathComponent("Exevery-" + UUID().uuidString)
            try FileManager.default.createDirectory(at:directory,withIntermediateDirectories:false,attributes:[.posixPermissions:0o700])
            let file = File(url:directory.appendingPathComponent(filename),addresses:visited)
            do {
                if let next = try fetch(current,file.url) {
                    file.remove()
                    guard visited.count < 5, !visited.contains(next), Self.host(next) != nil else {
                        throw Failure("invalid_redirect")
                    }
                    current = next
                    continue
                }
                let input = try FileHandle(forReadingFrom:file.url)
                defer { try? input.close() }
                guard try input.seekToEnd() <= 536870912 else { throw Failure("invalid_installer") }
                try input.seek(toOffset:0)
                let header = try input.read(upToCount:8) ?? Data()
                let signature: [UInt8] = filename.lowercased().hasSuffix(".msi")
                    ? [0xd0,0xcf,0x11,0xe0,0xa1,0xb1,0x1a,0xe1] : [0x4d,0x5a]
                guard header.starts(with:signature) else { throw Failure("invalid_installer") }
                return file
            } catch {
                file.remove()
                if (error as? Failure)?.code == "cancelled" { throw error }
                guard review(filename,current,true) == .local else { throw Failure("installer_download_failed") }
                return nil
            }
        }
    }

    // Pin the public address we checked. Do not follow redirects, inherit
    // proxy settings, or put a signed URL on the command line.
    public static func publicAddress(_ address: UInt32) -> Bool {
        let a = address >> 24, b = address >> 16 & 255
        return a > 0 && a < 224 && a != 10 && a != 127 && !(a == 100 && (64...127).contains(b))
            && !(a == 169 && b == 254) && !(a == 172 && (16...31).contains(b))
            && !(a == 192 && b == 168) && !(a == 198 && [18,19].contains(b))
            && ![0xc00000,0xc00002,0xc05863,0xc63364,0xcb0071].contains(address >> 8)
    }

    public static func fetch(_ address: String, to file: URL) throws -> String? {
        try transfer(address,to:file,status:nil)
    }

    private static func transfer(_ address:String,to file:URL,status:Transfer?) throws -> String? {
        let failure = Failure("installer_download_failed")
        guard let host = host(address) else { throw failure }
        var hints = addrinfo(), result: UnsafeMutablePointer<addrinfo>?
        hints.ai_family = AF_INET
        hints.ai_socktype = SOCK_STREAM
        guard getaddrinfo(host,nil,&hints,&result) == 0, let result else { throw failure }
        defer { freeaddrinfo(result) }
        let ip = result.pointee.ai_addr.withMemoryRebound(to:sockaddr_in.self,capacity:1) { $0.pointee.sin_addr }
        let value = UInt32(bigEndian:ip.s_addr)
        guard publicAddress(value) else { throw failure }
        let numeric = [24,16,8,0].map { String((value >> $0) & 255) }.joined(separator:".")
        let process = Process(), input = Pipe(), output = Pipe()
        process.executableURL = URL(fileURLWithPath:"/usr/bin/curl")
        process.arguments = ["-q","--config","-","--silent","--no-buffer","--fail","--globoff","--proto","=https",
                             "--noproxy","*","--resolve","\(host):443:\(numeric)","--connect-timeout","15",
                             "--max-filesize","536870912","--output",file.path,
                             "--write-out","%{http_code}\n%{redirect_url}"]
        // Read the final response's length without another request. Never
        // write headers to the destination or retain them in a diagnostic.
        process.arguments?.append(contentsOf:["--dump-header","-"])
        process.environment = [:]
        process.standardInput = input
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        if status?.cancelled == true { throw Failure("cancelled") }
        try process.run()
        status?.attach(process)
        defer { status?.attach(nil) }
        try input.fileHandleForWriting.write(contentsOf:Data("url = \"\(address)\"\n".utf8))
        input.fileHandleForWriting.closeFile()
        var answer = Data()
        while true {
            let chunk = output.fileHandleForReading.availableData
            if chunk.isEmpty { break }
            answer.append(chunk)
            if answer.count > 256 * 1024 {
                if process.isRunning { process.terminate() }
                throw failure
            }
            while let end = answer.range(of:Data("\r\n\r\n".utf8)) {
                let header = String(decoding:answer[..<end.lowerBound],as:UTF8.self)
                status?.header(header)
                answer = Data(answer[end.upperBound...])
            }
        }
        process.waitUntilExit()
        if status?.cancelled == true { throw Failure("cancelled") }
        guard process.terminationStatus == 0, let text = String(data:answer,encoding:.utf8) else { throw failure }
        if text == "200\n" { return nil }
        guard ["301","302","303","307","308"].contains(String(text.prefix(3))) else { throw failure }
        return String(text.dropFirst(4))
    }
}

extension RecipeDownload {
    @MainActor static var cancel: String {
        ["ko":"취소","ja":"キャンセル","zh-Hans":"取消","zh-Hant":"取消","de":"Abbrechen","fr":"Annuler",
         "es":"Cancelar","pt-BR":"Cancelar","ru":"Отмена"][InstallerCopy.language] ?? "Cancel"
    }

    @MainActor public static func prompt(_ file: String, _ address: String, _ failed: Bool) -> Choice {
        prompt(file, address, failed, location: nil)
    }

    @MainActor public static func downloadPanel(_ file:String, _ address:String,
                                                _ accept:String, details:String = "", terms:String? = nil) -> ReviewPanel {
        let panel = ReviewPanel(symbol:"arrow.down.circle",source:"Exevery · " + (host(address) ?? ""),
                    title:accept + " · " + file,details:address + (details.isEmpty ? "" : "\n\n" + details),
                    cancel:cancel)
        if let terms = InstallerPolicy.known(address)?.terms ?? terms { InstallerCopy.notice(panel,terms:terms) }
        return panel
    }

    @MainActor public static func chooseSource(_ panel:ReviewPanel, download:String, local:String) -> Choice {
        panel.action(local,code:2)
        panel.action(download,code:1)
        switch panel.present() {
        case 1: return .download
        case 2: return .local
        default: return .cancel
        }
    }

    public typealias InitialReview = @MainActor (_ file: String, _ address: String, _ location: NSView,
                                                 _ download: String, _ local: String, _ cancel: String) -> Choice

    @MainActor private static func prompt(_ file: String, _ address: String, _ failed: Bool, location: Location?, initial: InitialReview? = nil) -> Choice {
        guard CGSessionCopyCurrentDictionary() != nil else { return .cancel }
        let locale = InstallerCopy.language
        let messages = [
            "ko":["이 URL에서 설치 파일을 다운로드할까요?","주소를 확인하세요. 설치 파일은 다운로드 후 별도로 허락해야 실행됩니다.","다운로드","직접 파일 선택…","다운로드하지 못했습니다. 직접 받은 설치 파일을 선택할 수 있습니다."],
            "ja":["このURLからダウンロードしますか？","アドレスを確認してください。インストーラの実行には別途確認が必要です。","ダウンロード","ファイルを選択…","ダウンロードできません。手元のファイルを選べます。"],
            "zh-Hans":["从此网址下载安装程序？","请检查网址。下载后，需另行确认才能运行安装程序。","下载","选择本地文件…","下载失败。可以手动选择本地安装程序。"],
            "zh-Hant":["從這個網址下載安裝程式？","請檢查網址。下載後，需另行確認才能執行安裝程式。","下載","選擇本機檔案…","下載失敗。可以手動選擇本機安裝程式。"],
            "de":["Von dieser URL herunterladen?","Prüfe die Adresse. Der Start des Installationsprogramms erfordert eine weitere Bestätigung.","Laden","Datei auswählen…","Download fehlgeschlagen. Wähle eine lokale Datei aus."],
            "fr":["Télécharger depuis cette URL ?","Vérifiez l’adresse. Une autre confirmation sera demandée avant d’exécuter le programme d’installation.","Télécharger","Choisir un fichier…","Échec du téléchargement. Choisissez un fichier local."],
            "es":["¿Descargar desde esta URL?","Revisa la dirección. Se pedirá otra confirmación antes de ejecutar el instalador.","Descargar","Elegir archivo…","Error de descarga. Puedes elegir un archivo local."],
            "pt-BR":["Baixar desta URL?","Verifique o endereço. Uma nova confirmação será solicitada antes de executar o instalador.","Baixar","Escolher arquivo…","Falha ao baixar. Escolha um arquivo local."],
            "ru":["Скачать с этого адреса?","Проверьте адрес. Перед запуском установщика потребуется отдельное подтверждение.","Скачать","Выбрать файл…","Не удалось скачать. Выберите локальный файл."]
        ]
        let text = messages[locale] ?? ["Download the installer from this URL?","Check the address. Running the installer requires separate approval after the download.","Download","Choose local file…","Download failed. You can choose a local installer instead."]
        if !failed, let initial, let location {
            return initial(file, address, location.row(), text[2], text[3], cancel)
        }
        let panel = failed
            ? ReviewPanel(symbol:"exclamationmark.triangle",source:"Exevery · " + (host(address) ?? ""),
                          title:text[4],details:file + "\n" + address,cancel:cancel)
            : downloadPanel(file,address,text[2])
        let note = NSTextField(wrappingLabelWithString:text[1])
        note.textColor = ReviewStyle.muted
        note.preferredMaxLayoutWidth = 464
        panel.addRow(note)
        if failed {
            panel.action(text[3],code:2)
            return panel.present() == 2 ? .local : .cancel
        }
        if let location { panel.addRow(location.row()) }
        return chooseSource(panel,download:text[2],local:text[3])
    }

    /// A retained copy is never the disposable staging file. Never replace a
    /// previous download, even when the installer names are identical.
    static func keep(_ file:URL, in folder:URL) throws -> URL {
        let base = file.deletingPathExtension().lastPathComponent
        for n in 1...1000 {
            let name = n == 1 ? file.lastPathComponent : "\(base) (\(n)).\(file.pathExtension)"
            let candidate = folder.appendingPathComponent(name)
            do {
                try FileManager.default.copyItem(at:file,to:candidate)
                return candidate
            } catch CocoaError.fileWriteFileExists { continue }
        }
        throw Failure("installer_save_failed")
    }

    @MainActor public func interactive(initial: InitialReview? = nil, redirect: InitialReview? = nil,
                                       allowSameOrigin: Bool = false,
                                       check:() throws -> Void = {},
                                       transferProgress: (@MainActor (Int64,Int64?) -> Void)? = nil,
                                       reviewRedirect: (@MainActor (Bool) -> Void)? = nil) throws -> File? {
        let location = Location()
        var first = true
        guard let file = try select(review:{ file, address, failed in
            if !first { reviewRedirect?(failed) }
            let review = first ? initial : redirect
            defer { first = false }
            return Self.prompt(file, address, failed, location: location, initial: review)
        },allowSameOrigin:allowSameOrigin,check:check,fetch:{ address,file in
            try Self.download(address,to:file,location:location,progress:transferProgress)
        }) else { return nil }
        do {
            try check()
            if let folder = location.folder { _ = try Self.keep(file.url,in:folder) }
            return file
        } catch {
            file.remove()
            throw error
        }
    }

    public static func choose(_ download: [String:Any], on bridge: ShellHTTPBridge,
                              progress: (@MainActor @Sendable (Int64,Int64?) -> Void)? = nil) -> ShellHTTPResponse {
        do {
            let request = try RecipeDownload(download)
            let options = RecipeInstallReview.decode(download["review"])
            let choose: @MainActor @Sendable () throws -> (File?,URL?,RecipeInstallReview.Selection?) = {
                try InstallerCopy.withLanguage(options?.uiLanguage) {
                    let panel = options.map { RecipeInstallReview.Panel($0,terms:request.terms) }
                    if let page = request.page {
                        guard let panel else {
                            guard let file = request.pickFromPage() else { throw Failure("cancelled") }
                            return (nil,file,nil)
                        }
                        let drop = InstallerDrop(filename:request.filename)
                        guard panel.show(request.filename,page,drop,"","",cancel) == .local,
                              let file = drop.selected else { throw Failure("cancelled") }
                        return (nil,file,panel.selection)
                    }
                    let show: InitialReview? = panel.map { $0.show }
                    let file = try request.interactive(initial:show,redirect:show,allowSameOrigin:true,
                                                       transferProgress:progress)
                    return (file,nil,panel?.selection)
                }
            }
            let (result,picked,selection) = try Thread.isMainThread
                ? MainActor.assumeIsolated { try choose() }
                : DispatchQueue.main.sync { try choose() }
            guard let url = result?.url ?? picked else { return bridge.jsonResponse(statusCode:200,object:["ok":true,"local":true]) }
            var reply: [String:Any] = ["ok":true,"path":url.path,"cancelled":false]
            if let file = result, let bytes = try? file.url.resourceValues(forKeys: [.fileSizeKey]).fileSize {
                reply["downloadedBytes"] = bytes
            }
            if let selection {
                reply["selection"] = selection.fields
                if selection.install { reply["installerDigest"] = try? TemplateInstaller.checksum(path:url.path) }
            }
            if let result { bridge.pendingInstallers.hold(result) }
            return bridge.jsonResponse(statusCode:200,object:reply)
        } catch {
            return bridge.jsonResponse(statusCode:200,object:["ok":true,"cancelled":true,"path":""])
        }
    }
}

extension RecipeDownload {
    @MainActor private final class Location: NSObject {
        var folder: URL?
        private let labels: [String] = {
            let text = [
                "ko":["설치 후 임시 파일 삭제","설치 파일 보관…","다운로드 중"],
                "ja":["インストール後に一時ファイルを削除","インストーラを保存…","ダウンロード中"],
                "zh-Hans":["安装后删除临时文件","保留安装程序…","正在下载"],
                "zh-Hant":["安裝後刪除暫存檔","保留安裝程式…","正在下載"],
                "de":["Temporäre Datei nach Installation löschen","Installer behalten…","Download läuft"],
                "fr":["Supprimer le fichier après installation","Conserver le programme…","Téléchargement"],
                "es":["Eliminar el archivo tras la instalación","Guardar en carpeta…","Descargando"],
                "pt-BR":["Apagar o arquivo após a instalação","Salvar na pasta…","Baixando"],
                "ru":["Удалить файл после установки","Сохранить установщик…","Загрузка"]
            ]
            return text[InstallerCopy.language] ?? ["Delete temporary file after setup","Keep installer…","Downloading"]
        }()
        var title: String { labels[2] }
        var path: String { folder?.path ?? labels[0] }
        private var field = NSTextField(labelWithString:"")
        private var clear: NSButton?
        func row() -> NSView {
            field = NSTextField(labelWithString:path)
            field.lineBreakMode = .byTruncatingMiddle
            field.toolTip = path
            field.setContentCompressionResistancePriority(.defaultLow, for:.horizontal)
            field.setContentHuggingPriority(.defaultLow, for:.horizontal)
            field.textColor = ReviewStyle.muted
            let button = ReviewButton(title:labels[1],target:self,action:#selector(pick(_:)))
            button.isBordered = false
            let reset = NSButton(image:NSImage(systemSymbolName:"xmark.circle.fill",accessibilityDescription:labels[0])!,
                                 target:self,action:#selector(resetFolder))
            reset.isBordered = false
            reset.contentTintColor = ReviewStyle.muted
            reset.isHidden = folder == nil
            reset.toolTip = labels[0]
            clear = reset
            return NSStackView(views:[field,reset,button])
        }
        @objc private func pick(_ sender:NSButton) {
            let dialog = NSOpenPanel()
            dialog.title = labels[1]
            dialog.prompt = labels[1].trimmingCharacters(in: CharacterSet(charactersIn: "…"))
            dialog.canChooseFiles = false
            dialog.canChooseDirectories = true
            dialog.canCreateDirectories = true
            dialog.allowsMultipleSelection = false
            dialog.directoryURL = folder ?? FileManager.default.urls(for:.downloadsDirectory,in:.userDomainMask).first
            if dialog.runModal() == .OK { folder = dialog.url }
            update()
        }
        @objc private func resetFolder() { folder = nil; update() }
        private func update() { field.stringValue = path; field.toolTip = path; clear?.isHidden = folder == nil }
    }

    final class Transfer: @unchecked Sendable {
        private let lock = NSLock()
        private var process: Process?
        private var stopped = false
        private var length: Int64?
        private var completion: Result<String?,Error>?
        var cancelled: Bool { lock.withLock { stopped } }
        var total: Int64? { lock.withLock { length } }
        var result: Result<String?,Error>? { lock.withLock { completion } }
        func finish(_ result:Result<String?,Error>) { lock.withLock { completion = result } }
        func attach(_ task:Process?) {
            lock.withLock {
                process = task
                if stopped, let task, task.isRunning { task.terminate() }
            }
        }
        func cancel() {
            lock.withLock {
                stopped = true
                if let process, process.isRunning { process.terminate() }
            }
        }
        func header(_ text:String) {
            let size = text.components(separatedBy:"\r\n").compactMap { line -> Int64? in
                let pair = line.split(separator:":",maxSplits:1)
                guard pair.count == 2, pair[0].lowercased() == "content-length" else { return nil }
                return Int64(pair[1].trimmingCharacters(in:.whitespaces))
            }.first
            lock.withLock { length = size.flatMap { $0 > 0 ? $0 : nil } }
        }
    }

    @MainActor private static func download(_ address:String,to file:URL,location:Location,
                                            progress: (@MainActor (Int64,Int64?) -> Void)?) throws -> String? {
        let task = Transfer()
        let panel = ReviewPanel(symbol:"arrow.down.circle.fill",source:location.title+" · "+(host(address) ?? ""),
                                title:file.lastPathComponent,details:location.path,cancel:cancel)
        let bar = ReviewProgress()
        bar.setAccessibilityLabel(location.title)
        panel.addRow(bar)
        let amount = NSTextField(labelWithString:"0 B")
        amount.font = .monospacedDigitSystemFont(ofSize:13,weight:.medium)
        amount.textColor = ReviewStyle.muted
        panel.addRow(amount)
        DispatchQueue.global(qos:.userInitiated).async {
            task.finish(Result { try transfer(address,to:file,status:task) })
        }
        let updates = DownloadUpdates()
        progress?(0,nil)
        let timer = Timer(timeInterval:0.15,repeats:true) { _ in
            MainActor.assumeIsolated {
                let bytes = Int64((try? file.resourceValues(forKeys:[.fileSizeKey]).fileSize) ?? 0)
                if updates.due(bytes:bytes, now:ProcessInfo.processInfo.systemUptime) {
                    progress?(bytes,task.total)
                }
                let received = ByteCountFormatter.string(fromByteCount:bytes,countStyle:.file)
                if let total = task.total {
                    let fraction = min(1, Double(bytes) / Double(total))
                    bar.fraction = fraction
                    amount.stringValue = "\(received) / \(ByteCountFormatter.string(fromByteCount:total,countStyle:.file))    \(Int(fraction*100))%"
                } else {
                    bar.fraction = nil
                    amount.stringValue = received
                }
                bar.setAccessibilityValue(amount.stringValue)
                if task.result != nil && NSApp.modalWindow === panel { NSApp.stopModal() }
            }
        }
        RunLoop.main.add(timer,forMode:.modalPanel)
        defer { timer.invalidate() }
        _ = panel.present { task.cancel() }
        guard let result = task.result, !task.cancelled else { task.cancel(); throw Failure("cancelled") }
        let redirect = try result.get()
        if redirect == nil, let size = try file.resourceValues(forKeys:[.fileSizeKey]).fileSize {
            progress?(Int64(size),task.total)
        }
        return redirect
    }
}

// Keep slow transfers observable without sending a notification on every redraw.
@MainActor final class DownloadUpdates {
    private var next: TimeInterval = 0
    private var previous: Int64 = 0

    func due(bytes: Int64, now: TimeInterval) -> Bool {
        guard bytes > previous, now >= next else { return false }
        previous = bytes
        next = now + 5
        return true
    }
}
