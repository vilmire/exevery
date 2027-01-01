import Foundation
import Darwin

public enum ShellLoopbackAliasResult: Sendable {
    case applied, cancelled, failed
}

public protocol ShellLoopbackAliasStore: AnyObject, Sendable {
    func activeAddresses() -> Set<String>
    func activate(_ address: String) -> ShellLoopbackAliasResult
}

public final class SystemLoopbackAliasStore: ShellLoopbackAliasStore {
    public init() {}

    public func activeAddresses() -> Set<String> {
        var interfaces: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&interfaces) == 0, let first = interfaces else { return [] }
        defer { freeifaddrs(first) }
        var addresses = Set<String>()
        for entry in sequence(first: first, next: { $0.pointee.ifa_next }) {
            let iface = entry.pointee
            guard iface.ifa_flags & UInt32(IFF_LOOPBACK) != 0,
                  let addr = iface.ifa_addr, addr.pointee.sa_family == sa_family_t(AF_INET) else { continue }
            let ipv4 = addr.withMemoryRebound(to: sockaddr_in.self, capacity: 1) { $0.pointee.sin_addr }
            let value = UInt32(bigEndian: ipv4.s_addr)
            let text = [value >> 24, value >> 16 & 255, value >> 8 & 255, value & 255].map(String.init).joined(separator: ".")
            addresses.insert(text)
        }
        return addresses
    }

    public func activate(_ address: String) -> ShellLoopbackAliasResult {
        guard ShellLoopbackAliases.isAdditionalAddress(address) else { return .failed }
        if activeAddresses().contains(address) { return .applied }
        // The only interpolated value has been parsed as canonical numeric
        // IPv4 in 127/8. No user path, command, or app name reaches the shell.
        let command = "/sbin/ifconfig lo0 alias \(address) netmask 255.255.255.255"
        let prompt: String
        switch ShellShortcutLauncher.currentLocale() {
        case "ko": prompt = "로컬 주소 \(address) 추가에 관리자 승인이 필요합니다. Mac을 재시동하면 이 주소는 사라집니다."
        case "ja": prompt = "Exevery が Mac の再起動までローカルアドレス \(address) を追加するには管理者の承認が必要です。"
        case "zh-Hans": prompt = "Exevery 需要管理员批准才能添加本地地址 \(address)，有效期至 Mac 重新启动。"
        case "zh-Hant": prompt = "Exevery 需要管理員核准才能加入本機位址 \(address)，有效至 Mac 重新啟動。"
        case "de": prompt = "Exevery benötigt Administratorrechte, um die lokale Adresse \(address) bis zum Neustart des Mac hinzuzufügen."
        case "fr": prompt = "Exevery a besoin de l’accord d’un administrateur pour ajouter l’adresse locale \(address) jusqu’au redémarrage du Mac."
        case "es": prompt = "Exevery necesita permiso de administrador para añadir la dirección local \(address) hasta que se reinicie el Mac."
        case "pt-BR": prompt = "Exevery precisa de autorização do administrador para adicionar o endereço local \(address) até o Mac reiniciar."
        case "ru": prompt = "Exevery требуется разрешение администратора, чтобы добавить локальный адрес \(address) до перезагрузки Mac."
        default: prompt = "Exevery needs administrator approval to add the local address \(address) until this Mac restarts."
        }
        let script = """
        try
            do shell script "\(command)" with prompt "\(prompt)" with administrator privileges
        on error number -128
            return "cancelled"
        end try
        """
        let output = Pipe()
        let process = Process()
        process.executableURL = URL(fileURLWithPath: "/usr/bin/osascript")
        process.arguments = ["-e", script]
        process.standardInput = FileHandle.nullDevice
        process.standardOutput = output
        process.standardError = FileHandle.nullDevice
        do { try process.run() } catch { return .failed }
        process.waitUntilExit()
        if activeAddresses().contains(address) { return .applied }
        let response = String(decoding: output.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        return response.trimmingCharacters(in: .whitespacesAndNewlines) == "cancelled" ? .cancelled : .failed
    }
}

enum ShellLoopbackAliases {
    private static let marker = "EXEVERY_LOOPBACK_ALIAS_REQUIRED address="
    static let applyLock = NSLock()

    static func isAdditionalAddress(_ address: String) -> Bool {
        let octets = address.split(separator: ".", omittingEmptySubsequences: false).compactMap { UInt8($0) }
        return octets.count == 4 && octets.first == 127
            && octets.map(String.init).joined(separator: ".") == address
            && !["127.0.0.0", "127.0.0.1", "127.255.255.255"].contains(address)
    }

    static func savedFile(in instance: URL) -> URL {
        instance.appendingPathComponent("loopback-aliases.json")
    }

    static func saved(in instance: URL) -> Set<String> {
        guard let bytes = try? Data(contentsOf: savedFile(in: instance)),
              let list = try? JSONDecoder().decode([String].self, from: bytes) else { return [] }
        return Set(list.filter(isAdditionalAddress))
    }

    static func save(_ addresses: Set<String>, in instance: URL) throws {
        try JSONEncoder().encode(addresses.sorted()).write(to: savedFile(in: instance), options: .atomic)
    }

    // A launcher dependency is distinct from addresses a user saved for later.
    static func declare(_ address: String, in instance: URL) throws {
        guard isAdditionalAddress(address) else { throw CocoaError(.fileWriteInvalidFileName) }
        try Data(address.utf8).write(to: instance.appendingPathComponent("required-loopback"), options:.withoutOverwriting)
    }

    static func required(in instance: URL) throws -> String? {
        let fd = open(instance.appendingPathComponent("required-loopback").path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK)
        if fd < 0 && errno == ENOENT { return nil }
        guard fd >= 0 else { throw CocoaError(.fileReadUnknown) }
        let handle = FileHandle(fileDescriptor:fd,closeOnDealloc:true)
        defer { try? handle.close() }
        var info = stat()
        guard fstat(fd,&info) == 0, info.st_mode & S_IFMT == S_IFREG, info.st_nlink == 1,
              let bytes = try handle.read(upToCount:16), bytes.count == info.st_size,
              let address = String(data:bytes,encoding:.ascii), isAdditionalAddress(address) else {
            throw CocoaError(.fileReadCorruptFile)
        }
        return address
    }

    static func requested(in instance: URL) -> Set<String> {
        let keys: Set<URLResourceKey> = [.isRegularFileKey, .contentModificationDateKey]
        let logs = instance.appendingPathComponent("logs", isDirectory: true)
        let files = (try? FileManager.default.contentsOfDirectory(at: logs, includingPropertiesForKeys: Array(keys))) ?? []
        let recent = files.compactMap { file -> (URL, Date)? in
            let name = file.lastPathComponent
            guard name == "install.log" || (name.hasPrefix("metal-launch-") && file.pathExtension == "log"),
                  let values = try? file.resourceValues(forKeys: keys), values.isRegularFile == true else { return nil }
            return (file, values.contentModificationDate ?? .distantPast)
        }.sorted { $0.1 > $1.1 }.prefix(4)
        return Set(recent.flatMap { file, _ in
            let fd = open(file.path, O_RDONLY | O_NOFOLLOW | O_NONBLOCK)
            guard fd >= 0 else { return [String]() }
            let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
            defer { try? handle.close() }
            var status = stat()
            guard fstat(fd, &status) == 0, status.st_mode & S_IFMT == S_IFREG else { return [] }
            // Startup diagnostics often precede a long stream of unrelated messages.
            let span = 128 * 1024
            let size = Int(status.st_size)
            var result = [String]()
            for offset in size <= span * 2 ? [0] : [0, size - span] {
                let count = size <= span * 2 ? size : span
                guard count > 0, (try? handle.seek(toOffset:UInt64(offset))) != nil,
                      let bytes = try? handle.read(upToCount:count) else { continue }
                var lines = String(decoding:bytes,as:UTF8.self).split(omittingEmptySubsequences:false,whereSeparator:\.isNewline)[...]
                if offset > 0 { lines = lines.dropFirst() }
                if offset + bytes.count < size { lines = lines.dropLast() }
                for line in lines where line.hasPrefix(marker) {
                    let address = String(line.dropFirst(marker.count))
                    if isAdditionalAddress(address) { result.append(address) }
                }
            }
            return result
        })
    }
}

extension ShellHTTPBridge {
    private func loopbackAliasInstance(_ instanceID: String) -> URL? {
        guard let instance = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID),
              FileManager.default.fileExists(atPath: instance.appendingPathComponent("instance.json").path) else { return nil }
        return instance
    }

    func prepareLauncherAddress(instanceID: String) -> ShellHTTPResponse? {
        guard let instance = loopbackAliasInstance(instanceID) else { return nil }
        do {
            guard let address = try ShellLoopbackAliases.required(in:instance),
                  !loopbackAliasStore.activeAddresses().contains(address) else { return nil }
            guard ShellLoopbackAliases.applyLock.try() else {
                return errorResponse(statusCode:409,code:"loopback_alias_busy",message:"Another address is being applied.")
            }
            defer { ShellLoopbackAliases.applyLock.unlock() }
            if loopbackAliasStore.activeAddresses().contains(address) { return nil }
            if case .applied = loopbackAliasStore.activate(address),
               loopbackAliasStore.activeAddresses().contains(address),
               try ShellLoopbackAliases.required(in:instance) == address { return nil }
        } catch {
            return errorResponse(statusCode:409,code:"invalid_loopback_address",message:"Check the local address in the launcher recipe.")
        }
        return errorResponse(statusCode:409,code:"loopback_alias_required",message:"The launcher needs its local address before it can start.")
    }

    func handleLoopbackAliases(instanceID: String) -> ShellHTTPResponse {
        guard let instance = loopbackAliasInstance(instanceID) else {
            return errorResponse(statusCode: 404, code: "instance_not_found", message: "Windows environment not found.")
        }
        let saved = ShellLoopbackAliases.saved(in: instance)
        let required = try? ShellLoopbackAliases.required(in:instance)
        var addresses = saved.union(ShellLoopbackAliases.requested(in: instance))
        if let required { addresses.insert(required) }
        let active = loopbackAliasStore.activeAddresses()
        return jsonResponse(statusCode: 200, object: ["addresses": addresses.sorted().map { address in
            ["address": address, "active": active.contains(address), "saved": saved.contains(address), "required": required == address]
        }])
    }

    func handleLoopbackAliasSave(body: Data?) -> ShellHTTPResponse {
        guard let fields = jsonObject(in: body),
              let instanceID = trimmedString("instance_id", in: fields),
              let address = fields["address"] as? String, ShellLoopbackAliases.isAdditionalAddress(address) else {
            return errorResponse(statusCode: 400, code: "invalid_loopback_address", message: "Enter an additional IPv4 local address starting with 127.")
        }
        let previous = fields["previous_address"] as? String
        if fields["previous_address"] != nil && previous?.isEmpty != false {
            return errorResponse(statusCode: 400, code: "invalid_loopback_address", message: "Select the saved address to edit.")
        }
        guard let instance = loopbackAliasInstance(instanceID) else {
            return errorResponse(statusCode: 404, code: "instance_not_found", message: "Windows environment not found.")
        }
        guard ShellLoopbackAliases.applyLock.try() else {
            return errorResponse(statusCode: 409, code: "loopback_alias_busy", message: "Another local address is being applied.")
        }
        defer { ShellLoopbackAliases.applyLock.unlock() }
        var saved = ShellLoopbackAliases.saved(in: instance)
        if let previous {
            guard saved.remove(previous) != nil else {
                return errorResponse(statusCode: 404, code: "loopback_alias_not_saved", message: "The address to edit is no longer saved in this environment.")
            }
        }
        saved.insert(address)
        do {
            try ShellLoopbackAliases.save(saved, in: instance)
        } catch {
            return errorResponse(statusCode: 500, code: "loopback_alias_save_failed", message: "Exevery could not save the local address.")
        }
        return jsonResponse(statusCode: 200, object: ["ok": true])
    }

    func handleLoopbackAliasApply(body: Data?) -> ShellHTTPResponse {
        guard let fields = jsonObject(in: body),
              let instanceID = trimmedString("instance_id", in: fields),
              let address = fields["address"] as? String, ShellLoopbackAliases.isAdditionalAddress(address) else {
            return errorResponse(statusCode: 400, code: "invalid_loopback_address", message: "Select a detected local address.")
        }
        guard let instance = loopbackAliasInstance(instanceID) else {
            return errorResponse(statusCode: 404, code: "instance_not_found", message: "Windows environment not found.")
        }
        guard ShellLoopbackAliases.applyLock.try() else {
            return errorResponse(statusCode: 409, code: "loopback_alias_busy", message: "Another local address is being applied.")
        }
        defer { ShellLoopbackAliases.applyLock.unlock() }
        var saved = ShellLoopbackAliases.saved(in: instance)
        guard saved.contains(address) || (try? ShellLoopbackAliases.required(in:instance)) == address
                || ShellLoopbackAliases.requested(in: instance).contains(address) else {
            return errorResponse(statusCode: 404, code: "loopback_alias_not_requested", message: "This environment has not requested that local address.")
        }
        switch loopbackAliasStore.activate(address) {
        case .cancelled:
            return jsonResponse(statusCode: 200, object: ["ok": true, "cancelled": true])
        case .failed:
            return errorResponse(statusCode: 500, code: "loopback_alias_failed", message: "macOS could not add the local address.")
        case .applied:
            if saved.insert(address).inserted {
                do {
                    try ShellLoopbackAliases.save(saved, in: instance)
                } catch {
                    return errorResponse(statusCode: 500, code: "loopback_alias_save_failed", message: "The address is active. Exevery could not save it for this environment.")
                }
            }
            return jsonResponse(statusCode: 200, object: ["ok": true, "active": true])
        }
    }
}
