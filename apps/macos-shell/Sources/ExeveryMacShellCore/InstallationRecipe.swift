import Foundation
import Darwin

/// Diagnostic data only. Never load executable rules from a saved report.
struct InstallationRecipe: Codable {
    let id: String?
    let title: String?
    let revision: Int?
    let code: String?
    let source: String
    let authored: String?
    let locale: String?

    static func parse(_ value: Any) throws -> Self {
        let data = try JSONSerialization.data(withJSONObject: value, options: .fragmentsAllowed)
        guard data.count <= 128 * 1024 else { throw Failure.invalid }
        let recipe = try JSONDecoder().decode(Self.self, from: data)
        guard recipe.source.utf8.count <= 32768, (recipe.authored?.utf8.count ?? 0) <= 65536,
              !recipe.source.isEmpty || recipe.code?.isEmpty == false,
              [recipe.id, recipe.title, recipe.code, recipe.locale].allSatisfy({ ($0?.utf8.count ?? 0) <= 1024 }),
              (recipe.revision ?? 0) >= 0 else { throw Failure.invalid }
        return recipe
    }

    private enum Failure: Error { case invalid }
    private struct Instance: Decodable {
        let instance_id, created_at, profile_slug: String
    }
    struct Record: Codable {
        let instance_id, created_at: String
        let recipe: InstallationRecipe
    }

    private static func read(_ file: URL, limit: Int) throws -> Data {
        let fd = Darwin.open(file.path, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK)
        guard fd >= 0 else { throw Failure.invalid }
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        defer { try? handle.close() }
        var info = stat()
        guard fstat(fd, &info) == 0, info.st_mode & S_IFMT == S_IFREG, info.st_size <= limit,
              let data = try handle.read(upToCount: limit + 1), data.count == info.st_size
        else { throw Failure.invalid }
        return data
    }

    private static func instance(_ dir: URL) throws -> Instance {
        let data = try read(dir.appendingPathComponent("instance.json"), limit: 4 * 1024 * 1024)
        let record = try JSONDecoder().decode(Instance.self, from: data)
        guard record.instance_id == dir.lastPathComponent, !record.created_at.isEmpty else { throw Failure.invalid }
        return record
    }

    func save(in dir: URL, scan: String? = nil, drives: Bool? = nil) throws {
        let instance = try Self.instance(dir)
        let data = try JSONEncoder().encode(Record(instance_id: instance.instance_id, created_at: instance.created_at, recipe: self))
        try data.write(to: dir.appendingPathComponent("installation-recipe.json"), options: .withoutOverwriting)
        if let scan {
            var binding: [String: Any] = ["instance_id":instance.instance_id,"created_at":instance.created_at,
                                          "source":scan]
            if let drives { binding["drives"] = drives }
            try JSONSerialization.data(withJSONObject: binding).write(to: dir.appendingPathComponent("library-scan.json"), options: .withoutOverwriting)
        }
    }

    static func load(in dir: URL) throws -> Record {
        let instance = try instance(dir)
        let saved = dir.appendingPathComponent("installation-recipe.json")
        var info = stat()
        if lstat(saved.path, &info) != 0 {
            guard errno == ENOENT else { throw Failure.invalid }
            // Only the locked copy belongs to this installation.
            let profile = dir.appendingPathComponent("profile", isDirectory: true)
            guard try profile.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink == false else { throw Failure.invalid }
            let data = try read(profile.appendingPathComponent("install.luau"), limit: 65536)
            guard let source = String(data: data, encoding: .utf8), !source.isEmpty else { throw Failure.invalid }
            let recipe = Self(id: instance.profile_slug, title: nil, revision: nil, code: nil,
                              source: source, authored: nil, locale: nil)
            return Record(instance_id: instance.instance_id, created_at: instance.created_at, recipe: recipe)
        }
        let data = try read(saved, limit: 256 * 1024)
        let record = try JSONDecoder().decode(Record.self, from: data)
        guard record.instance_id == instance.instance_id, record.created_at == instance.created_at else { throw Failure.invalid }
        return record
    }
}

extension ShellHTTPBridge {
    func handleInstallationRecipe(instanceID: String) -> ShellHTTPResponse {
        guard let dir = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID)
        else { return invalidInstanceIDResponse() }
        guard let record = try? InstallationRecipe.load(in: dir),
              let object = try? JSONSerialization.jsonObject(with: JSONEncoder().encode(record)) as? [String: Any]
        else { return jsonResponse(statusCode: 200, object: ["ok": true]) }
        return jsonResponse(statusCode: 200, object: object.merging(["ok": true]) { first, _ in first })
    }
}
