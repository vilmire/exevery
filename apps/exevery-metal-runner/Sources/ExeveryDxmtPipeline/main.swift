// exevery-dxmt-pipeline: Exevery's adaptation of Recall's scripts/portable_pipeline.swift
// (https://github.com/AsherJN/recall, commit baea068, Apache License 2.0,
// Copyright 2026 Joshua Asher Nelson; see THIRD_PARTY_NOTICES.md). Changes from Recall:
// - Arguments name the cache root, the runtime's tool folder and any number of programs
//   to warm, instead of one game's install root and app.
// - The cache namespace comes from DXMT_PIPELINE_CACHE_NAMESPACE (exevery-core sets it),
//   not a fixed one.
// - --consolidate does only the before-launch folding of earlier folders; the metal runner
//   runs it before every launch. Warming happens after a session only, so no launch waits.
// - --after-session detaches into its own session, records its pid so the next launch can
//   stop it, and keeps one warm record per program.
//
//   exevery-dxmt-pipeline --consolidate   --root <dir> --tools <dir>
//   exevery-dxmt-pipeline --after-session --root <dir> --tools <dir> [--warm <program>]...
//
// <root> holds cache/pipelines (DXMT_PIPELINE_CACHE_PATH); for an instance it is
// <prefix>/.exevery-runtime-links. <tools> holds pipeline-prepare and pipeline-warm, built
// with the runtime's DXMT (the ARM64 + FEX bundle's wine/lib/wine/dxgi/dxmt/tools).
import Foundation
import CommonCrypto
import CryptoKit
import Darwin
import Metal

let fm = FileManager.default
struct Options { var mode = "", root = "", tools = "", warm: [String] = [] }
func parseOptions(_ args: [String]) -> Options? {
    var options = Options(), index = 1
    while index < args.count {
        let arg = args[index]
        switch arg {
        case "--consolidate", "--after-session": options.mode = arg
        case "--root", "--tools", "--warm":
            guard index + 1 < args.count, args[index + 1].hasPrefix("/") else { return nil }
            index += 1
            if arg == "--root" { options.root = args[index] }
            else if arg == "--tools" { options.tools = args[index] }
            else if options.warm.count < 8 { options.warm.append(args[index]) }
        default: return nil
        }
        index += 1
    }
    return options.mode.isEmpty || options.root.isEmpty || options.tools.isEmpty ? nil : options
}
guard let options = parseOptions(CommandLine.arguments) else {
    fputs("usage: exevery-dxmt-pipeline (--consolidate | --after-session) --root <dir> --tools <dir> [--warm <program>]...\n", stderr)
    exit(64)
}
let afterSession = options.mode == "--after-session"
let root = URL(fileURLWithPath: options.root).standardizedFileURL
let cache = root.appendingPathComponent("cache/pipelines")
// What the last preparation after a session added, for the next launch to report.
let report = root.appendingPathComponent("cache/prepared.json")
let helper = URL(fileURLWithPath: options.tools).appendingPathComponent("pipeline-prepare")
// The programs games run as (the ARM64 + FEX bundle's wine.app loader). Each has its own
// compiled-shader cache.
let warmTargets = options.warm.map { URL(fileURLWithPath: $0).standardizedFileURL }
// The identifier that names that cache: from an app's Info.plist, or from the one the loader
// carries in its own file.
func gameIdentifier(_ program: URL) -> String? {
    let info = program.pathExtension == "app" ? NSDictionary(contentsOf: program.appendingPathComponent("Contents/Info.plist"))
                                              : CFBundleCopyInfoDictionaryForURL(program as CFURL) as NSDictionary?
    return info?["CFBundleIdentifier"] as? String
}
let started = Date()
var child: Process?
var interrupted: Int32 = 0
signal(SIGTERM) { _ in interrupted = 1 }
signal(SIGINT) { _ in interrupted = 1 }
struct PreparationError: Error { let message: String }
func require(_ ok: Bool, _ message: String) throws { if !ok { throw PreparationError(message: message) } }
func json(_ url: URL, limit: Int = 2*1024*1024) throws -> [String: Any] {
    try require((try url.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0) < limit, "Metadata too large")
    return try JSONSerialization.jsonObject(with: Data(contentsOf: url)) as? [String: Any] ?? [:]
}
// The pack's catalog (archive.json) lists every prepared pipeline; DXMT reads up to 64 MiB of it.
let catalogLimit = 64*1024*1024
func save(_ value: Any, _ url: URL) throws { try JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]).write(to: url, options: .atomic) }
// Each read is released as it goes: a command-line tool's autorelease pool never
// drains on its own, and preparation hashes hundreds of MB per batch.
func sha(_ url: URL) throws -> String {
    let stream = try FileHandle(forReadingFrom: url); defer { try? stream.close() }
    var digest = SHA256()
    while try autoreleasepool(invoking: { () throws -> Bool in
        guard let data = try stream.read(upToCount: 131072), !data.isEmpty else { return false }
        digest.update(data: data); return true
    }) {}
    return digest.finalize().map { String(format: "%02x", $0) }.joined()
}
func keys(_ directory: URL) throws -> Set<String> {
    let path = directory.appendingPathComponent("archive.json")
    if !fm.fileExists(atPath: path.path) { return [] }
    let values = try json(path, limit: catalogLimit)["prepared_keys"] as? [String] ?? []
    try require(values.count <= 1048576 && values.allSatisfy { $0.count == 64 && $0.allSatisfy { "0123456789abcdef".contains($0) } }, "Invalid key catalog")
    return Set(values)
}
// The pack's archives, in the catalog's order: each one's hash and the pipelines it holds.
func packEntries(_ directory: URL) throws -> [(hash: String, keys: [String])] {
    let path = directory.appendingPathComponent("archive.json")
    if !fm.fileExists(atPath: path.path) { return [] }
    return (try json(path, limit: catalogLimit)["archives"] as? [[String: Any]] ?? []).compactMap { entry in
        guard let hash = entry["sha256"] as? String, hash.count == 64, hash.allSatisfy({ "0123456789abcdef".contains($0) }) else { return nil }
        return (hash, entry["prepared_keys"] as? [String] ?? [])
    }
}
// The pack's parts in the order the game loads them: each one's size and how many
// pipelines it holds.
let packSummary = root.appendingPathComponent("cache/pack.json")
func summarize(_ directory: URL) throws {
    let path = directory.appendingPathComponent("archive.json")
    guard fm.fileExists(atPath: path.path) else { try? fm.removeItem(at: packSummary); return }
    let parts = (try json(path, limit: catalogLimit)["archives"] as? [[String: Any]] ?? []).map { entry in
        [entry["bytes"] as? Int ?? 0, (entry["prepared_keys"] as? [Any])?.count ?? 0]
    }
    try save(["schema": 1, "parts": parts], packSummary)
}
// The game loads the pack's parts in order, as many as the app's Shader memory setting allows,
// so the slowest pipelines come first: by recorded build time per byte.
func orderSlowestFirst(_ directory: URL, _ costs: [String: Double]) throws {
    let path = directory.appendingPathComponent("archive.json")
    var manifest = try json(path, limit: catalogLimit)
    guard let archives = manifest["archives"] as? [[String: Any]] else { return }
    var density: [Double] = []
    for entry in archives {
        let bytes = Double(max(entry["bytes"] as? Int ?? 1, 1))
        let cost: Double = (entry["prepared_keys"] as? [String] ?? []).reduce(0.0) { $0 + (costs[$1] ?? 0) }
        density.append(cost / bytes)
    }
    let order: [Int] = archives.indices.sorted { (a: Int, b: Int) -> Bool in
        density[a] == density[b] ? a < b : density[a] > density[b]
    }
    manifest["archives"] = order.map { archives[$0] }
    try save(manifest, path)
}
// tick runs while the child does (false) and once after it exits (true).
func run(_ executable: URL, _ args: [String], _ env: [String: String]?, _ output: URL, _ seconds: Double, tick: ((Process, Bool) -> Void)? = nil) throws -> Int32 {
    let p = Process(); p.executableURL = executable; p.arguments = args; p.environment = env
    fm.createFile(atPath: output.path, contents: nil)
    let log = try FileHandle(forWritingTo: output); defer { try? log.close() }
    p.standardOutput = log; p.standardError = FileHandle.nullDevice
    try p.run(); child = p; defer { child = nil }
    let end = Date().addingTimeInterval(seconds)
    while p.isRunning && Date() < end && interrupted == 0 { Thread.sleep(forTimeInterval: 0.05); tick?(p, false) }
    if p.isRunning {
        p.terminate(); let grace = Date().addingTimeInterval(2)
        while p.isRunning && Date() < grace { Thread.sleep(forTimeInterval: 0.05) }
        if p.isRunning { kill(p.processIdentifier, SIGKILL) }
        p.waitUntilExit(); throw PreparationError(message: "Preparation cancelled or timed out")
    }
    p.waitUntilExit(); tick?(p, true); return p.terminationStatus
}
// Progress, one JSON line per step among the log lines.
func progress(_ phase: String, _ values: [String: Any] = [:]) {
    var value = values; value["graphics"] = phase
    guard let data = try? JSONSerialization.data(withJSONObject: value, options: [.sortedKeys]) else { return }
    print(String(decoding: data, as: UTF8.self)); fflush(stdout)
}
// Follows the preparation tool's log (DXMT_PIPELINE_CACHE_LOG), which records each pipeline as
// it is restored or compiled, and passes them on in batches: a short key, the milliseconds it
// took, and whether it is new.
final class PipelineFeed {
    let log: URL, previous: Set<String>
    var offset: UInt64 = 0, pending: [UInt8] = [], batch: [[Any]] = [], sent = Date(), counted = Date.distantPast
    // New pipelines built so far, passed on at most once a second.
    var built = Set<String>(), onBuilt: ((Int) -> Void)?
    init(_ log: URL, _ previous: Set<String>) { self.log = log; self.previous = previous }
    func poll(_ tool: Process, _ final: Bool) {
        if let handle = try? FileHandle(forReadingFrom: URL(fileURLWithPath: "\(log.path)-\(tool.processIdentifier).jsonl")) {
            defer { try? handle.close() }
            if let size = try? handle.seekToEnd(), size < offset { offset = 0; pending = [] } // The tool rotated it.
            try? handle.seek(toOffset: offset)
            if let data = try? handle.readToEnd() { offset += UInt64(data.count); pending += data }
        }
        while let end = pending.firstIndex(of: 10) {
            let line = Data(pending[..<end]); pending.removeSubrange(...end)
            guard let entry = (try? JSONSerialization.jsonObject(with: line)) as? [String: Any], entry["event"] as? String == "prewarm",
                  entry["success"] as? Bool == true, let key = entry["key"] as? String, validKey(key),
                  let us = (entry["duration_us"] as? NSNumber)?.doubleValue, us.isFinite, us >= 0 else { continue }
            batch.append([String(key.prefix(12)), (min(us, 600000000) / 100).rounded() / 10, !previous.contains(key)])
            if !previous.contains(key) { built.insert(key) }
        }
        if final || Date().timeIntervalSince(counted) >= 1 { counted = Date(); onBuilt?(built.count) }
        guard final || Date().timeIntervalSince(sent) >= 0.25 else { return }
        while !batch.isEmpty { progress("pipelines", ["items": Array(batch.prefix(400))]); batch.removeFirst(min(400, batch.count)) }
        sent = Date()
    }
}
func inventory(_ directory: URL) throws -> [String: String] {
    var result: [String: String] = [:]
    guard let it = fm.enumerator(at: directory, includingPropertiesForKeys: [.isSymbolicLinkKey,.isRegularFileKey]) else { return result }
    for case let file as URL in it {
        let value = try file.resourceValues(forKeys: [.isSymbolicLinkKey,.isRegularFileKey])
        try require(value.isSymbolicLink != true, "Cache contains a symbolic link")
        if value.isRegularFile == true { result[String(file.path.dropFirst(directory.path.count + 1))] = try autoreleasepool { try sha(file) } }
    }
    return result
}
// DXMT keeps what it learns in a folder named by a hash of this Mac's GPU, its macOS version and
// Metal's registry ID for the GPU. macOS assigns that ID anew at each restart, so before each
// session earlier folders are folded into the one the game will open now, and removed.
let namespaceBuild: String = {
    // As DXMT reads it: its own default when unset.
    let configured = ProcessInfo.processInfo.environment["DXMT_PIPELINE_CACHE_NAMESPACE"] ?? ""
    return configured.isEmpty ? "local-v1" : configured
}()
// The pack holds every learned pipeline, with no size limit but a free-space floor. Preparation
// goes in batches, each an archive added to the pack, so a session cut short keeps what it
// finished. A batch takes up to batchLimit pipelines, or about 150 seconds of their first
// builds, whichever is fewer.
let batchLimit = 2048, batchCost = 150_000_000.0
// Archives with fewer pipelines than this (the game's own, a batch cut short) are
// built again into the next batch, so the pack stays a few large files.
let smallArchive = 512, rebuildLimit = 4096
// The game holds what it loads of the pack in memory, about a byte per byte of archive, as much as
// the Shader memory setting allows. Every learned pipeline also goes into the game program's own
// shader cache after each session (warm), which costs no memory until the game uses one.
func validKey(_ key: String) -> Bool { key.count == 64 && key.allSatisfy { "0123456789abcdef".contains($0) } }
func hex(_ bytes: some Sequence<UInt8>) -> String { bytes.map { String(format: "%02x", $0) }.joined() }

struct CacheIdentity: Codable, Equatable {
    let namespace: String
    let macOS: String
    let gpu: String
    let registryID: UInt64

    var hashPrefix: String { "dxmt-render-cache-v2|\(namespace)|\(macOS)|" }
    var hashSuffix: String { "|\(gpu)" }

    var folderName: String { hex(SHA256.hash(data: Array("\(hashPrefix)\(registryID)\(hashSuffix)".utf8))) }

    func sameSystem(as other: Self) -> Bool {
        namespace == other.namespace && macOS == other.macOS && gpu == other.gpu
    }

    private static func recordPath(in folder: URL) -> URL {
        folder.appendingPathComponent("cache-identity-v1.json")
    }

    static func read(in folder: URL) -> Self? {
        let path = recordPath(in: folder)
        guard let values = try? path.resourceValues(forKeys: [.isRegularFileKey, .isSymbolicLinkKey, .fileSizeKey]),
              values.isRegularFile == true, values.isSymbolicLink == false, (values.fileSize ?? 4096) < 4096,
              let bytes = try? Data(contentsOf: path), let record = try? JSONDecoder().decode(Self.self, from: bytes),
              record.folderName == folder.lastPathComponent else { return nil }
        return record
    }

    func record(in folder: URL) {
        guard Self.read(in: folder) != self, let bytes = try? JSONEncoder().encode(self) else { return }
        try? bytes.write(to: Self.recordPath(in: folder), options: .atomic)
    }
}

func learnedFolders() throws -> [URL] {
    guard fm.fileExists(atPath: cache.path) else { return [] }
    return try fm.contentsOfDirectory(at: cache, includingPropertiesForKeys: [.isSymbolicLinkKey]).filter {
        validKey($0.lastPathComponent) && (try? $0.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == false
            && fm.fileExists(atPath: $0.appendingPathComponent("recipes").path)
    }
}
func learnedAt(_ folder: URL) -> Date {
    (try? folder.appendingPathComponent("recipes").resourceValues(forKeys: [.contentModificationDateKey]).contentModificationDate) ?? .distantPast
}
func fileBytes(_ url: URL) -> Int? { (try? url.resourceValues(forKeys: [.fileSizeKey]))?.fileSize }
func freeBytes() -> UInt64 { (try? fm.attributesOfFileSystem(forPath: root.path)[.systemFreeSize] as? UInt64) ?? 0 }
// Only a folder without a label needs the registry-ID search, over the IDs near
// the current one.
func sameMacFolders(_ folders: [URL], _ current: CacheIdentity) -> Set<String> {
    var found = Set<String>()
    var legacy: [Data: String] = [:]
    var newestLegacy: String?
    for folder in folders {
        let name = folder.lastPathComponent
        if let record = CacheIdentity.read(in: folder) {
            if record.sameSystem(as: current) {
                found.insert(name)
                break // Older folders cannot beat this one.
            }
            continue
        }
        if newestLegacy == nil { newestLegacy = name }
        var bytes = [UInt8]()
        var index = name.startIndex
        while index < name.endIndex {
            let end = name.index(index, offsetBy: 2)
            bytes.append(UInt8(name[index..<end], radix: 16)!)
            index = end
        }
        legacy[Data(bytes)] = name
    }
    guard let newestLegacy else { return found }
    // Compare the leading bytes in place and only construct Data for a possible
    // hit. The full digest still decides whether a folder belongs to this Mac.
    func prefix(_ bytes: UnsafeRawBufferPointer) -> UInt64 { bytes.loadUnaligned(as: UInt64.self) }
    let prefixes = Set(legacy.keys.map { $0.withUnsafeBytes(prefix) })
    let head = Array(current.hashPrefix.utf8), tail = Array(current.hashSuffix.utf8)
    var input = head + [UInt8](repeating: 0, count: 20) + tail // 20 decimal digits for UInt64.
    var digest = [UInt8](repeating: 0, count: Int(CC_SHA256_DIGEST_LENGTH))
    func match(_ registryID: UInt64) -> Bool {
        var decimal = String(registryID)
        decimal.withUTF8 { digits in
            input.withUnsafeMutableBufferPointer { buffer in
                let bytes = buffer.baseAddress!
                (bytes + head.count).update(from: digits.baseAddress!, count: digits.count)
                tail.withUnsafeBufferPointer { suffix in
                    (bytes + head.count + digits.count).update(from: suffix.baseAddress!, count: suffix.count)
                }
                _ = CC_SHA256(bytes, CC_LONG(head.count + digits.count + tail.count), &digest)
            }
        }
        guard digest.withUnsafeBytes({ prefixes.contains(prefix($0)) }),
              let name = legacy.removeValue(forKey: Data(digest)) else { return false }
        found.insert(name)
        return name == newestLegacy
    }
    for distance in UInt64(1)...(1 << 19) {
        if match(current.registryID &+ distance) || match(current.registryID &- distance) { break }
    }
    return found
}
// After a macOS update DXMT opens a new, empty folder, since its name hashes the macOS version.
// consolidate() moves the latest folder into it and lists its archives here: they hold GPU code
// the earlier macOS's compiler built. DXMT looks each pipeline up in them strictly and builds any
// that doesn't fit, so the first session starts with them rather than with nothing. The next
// preparation removes them and prepares every learned pipeline again for this macOS.
let earlierMacOS = "earlier-macos.json"
// The macOS and GPU the pack was last completed on: every learned pipeline prepared, none from an
// earlier macOS.
let optimizedRecord = root.appendingPathComponent("cache/optimized.json")
func dropArchives(_ folder: URL) throws {
    // The catalog goes first: without it the game loads no archive, whatever is left.
    for name in ["archive.json", "archives", earlierMacOS] where fm.fileExists(atPath: folder.appendingPathComponent(name).path) {
        try fm.removeItem(at: folder.appendingPathComponent(name))
    }
    try fm.createDirectory(at: folder.appendingPathComponent("archives"), withIntermediateDirectories: true)
}
// A folder another Mac's GPU filled (Migration Assistant) holds archives that can't fit this one;
// the record says which GPU the pack was last completed on. Without one, they're kept.
func builtForAnotherGPU(_ device: MTLDevice) -> Bool {
    for record in [optimizedRecord] {
        if let gpu = (try? json(record))?["gpu"] as? String { return gpu != device.name }
    }
    return false
}
func recordOptimized() {
    guard let device = MTLCreateSystemDefaultDevice() else { return }
    let record = ["macos": ProcessInfo.processInfo.operatingSystemVersionString, "gpu": device.name]
    if let saved = try? json(optimizedRecord), record.allSatisfy({ saved[$0.key] as? String == $0.value }) { return }
    try? save(record, optimizedRecord)
}

func lockCacheFolder(_ folder: URL) -> Int32? {
    let fd = open(folder.appendingPathComponent("write.lock").path, O_CREAT | O_RDWR | O_NOFOLLOW, 0o600)
    guard fd >= 0 else { return nil }
    guard flock(fd, LOCK_EX | LOCK_NB) == 0 else { close(fd); return nil }
    return fd
}

// Returns the folder the game opens in this restart, which need not exist yet.
func consolidate() throws -> URL {
    guard let device = MTLCreateSystemDefaultDevice() else { throw PreparationError(message: "No Metal device") }
    let identity = CacheIdentity(namespace: namespaceBuild, macOS: ProcessInfo.processInfo.operatingSystemVersionString,
                                 gpu: device.name, registryID: device.registryID)
    let current = cache.appendingPathComponent(identity.folderName)
    let folders = try learnedFolders()
    var earlier = folders.filter { $0.lastPathComponent != current.lastPathComponent }.sorted { learnedAt($0) > learnedAt($1) }
    let found = earlier.count
    guard found > 0 else {
        if !folders.isEmpty, CacheIdentity.read(in: current) != identity, let fd = lockCacheFolder(current) {
            defer { close(fd) }
            identity.record(in: current)
        }
        return current
    }
    // The writer lock the game and preparation take. A folder in use is left alone.
    var locks: [Int32] = []; defer { locks.forEach { close($0) } }
    for folder in folders {
        guard let lock = lockCacheFolder(folder) else {
            print("Earlier learned pipelines are in use; kept for the next session")
            return current
        }
        locks.append(lock)
    }
    var moved = "none"
    if !fm.fileExists(atPath: current.path) {
        let sameMac = sameMacFolders(earlier, identity)
        // The most recent folder becomes this restart's. Archives hold GPU code compiled
        // for its macOS version: from another macOS they're kept, listed as such
        // (earlierMacOS), until the next preparation replaces them; from another GPU they go.
        let base = earlier.first { sameMac.contains($0.lastPathComponent) } ?? earlier[0]
        earlier.removeAll { $0 == base }
        if !sameMac.contains(base.lastPathComponent) {
            try? fm.removeItem(at: base.appendingPathComponent("refresh-decision-native.json"))
            let hashes = (try? packEntries(base).map(\.hash)) ?? []
            if hashes.isEmpty || builtForAnotherGPU(device) { try dropArchives(base) }
            else { try save(["schema": 1, "archives": hashes], base.appendingPathComponent(earlierMacOS)) }
        }
        try fm.moveItem(at: base, to: current)
        moved = sameMac.contains(base.lastPathComponent) ? "same_macos" : "other_macos"
        identity.record(in: current)
    } else if folders.contains(where: { $0.lastPathComponent == current.lastPathComponent }) {
        identity.record(in: current)
    }
    // The rest add what this folder lacks, most expensive to build first, with
    // the shader libraries they need. Their archives are not merged: preparation
    // rebuilds them for the added pipelines.
    guard freeBytes() > 1 << 30 else { print("Earlier learned pipelines kept for the next session to preserve disk headroom"); return current }
    var added = 0
    let recipes = current.appendingPathComponent("recipes"), libraries = current.appendingPathComponent("libraries")
    for directory in [recipes, libraries] { try fm.createDirectory(at: directory, withIntermediateDirectories: true) }
    for donor in earlier {
        var entries: [(key: String, cost: Double, libraries: [String])] = []
        for file in try fm.contentsOfDirectory(at: donor.appendingPathComponent("recipes"), includingPropertiesForKeys: nil) {
            let key = file.deletingPathExtension().lastPathComponent
            guard file.pathExtension == "json", validKey(key), !fm.fileExists(atPath: recipes.appendingPathComponent(file.lastPathComponent).path),
                  let data = try? json(file), let cost = data["cost_us"] as? Double, cost.isFinite, cost >= 0, let recipe = data["recipe"] as? [String: Any] else { continue }
            let needed = ["vertex","fragment"].compactMap { (recipe[$0] as? [String: Any])?["library"] as? String }
            guard recipe["vertex"] != nil, needed.allSatisfy(validKey) else { continue }
            entries.append((key, cost, needed))
        }
        for entry in entries.sorted(by: { $0.cost > $1.cost }) {
            let missing = Set(entry.libraries.map { $0 + ".air" }).filter { !fm.fileExists(atPath: libraries.appendingPathComponent($0).path) }
            let sizes = ([("recipes", entry.key + ".json")] + missing.map { ("libraries", $0) }).map { fileBytes(donor.appendingPathComponent($0.0).appendingPathComponent($0.1)) }
            guard sizes.allSatisfy({ $0 != nil }) else { continue }
            for name in missing { try fm.copyItem(at: donor.appendingPathComponent("libraries").appendingPathComponent(name), to: libraries.appendingPathComponent(name)) }
            try fm.copyItem(at: donor.appendingPathComponent("recipes").appendingPathComponent(entry.key + ".json"), to: recipes.appendingPathComponent(entry.key + ".json"))
            added += 1
        }
    }
    for donor in earlier { try fm.removeItem(at: donor) }
    print("Kept learned pipelines from \(found) earlier folders: moved \(moved), \(added) added, \(earlier.count) removed")
    progress("kept", ["folders": found, "added": added])
    return current
}
// macOS keeps compiled shaders per program, and that cache is empty for a new program and after
// each macOS update, so every learned pipeline would be compiled again during play. pipeline-warm
// compiles them into the program's cache, costliest first. Before a session: once per program,
// macOS version and GPU, within a time budget. After one: every time, for every learned pipeline;
// Metal skips what the cache already holds.
func warm(_ folder: URL, _ costs: [String: Double], after: Bool = false) throws -> Int {
    var total = 0
    for app in warmTargets where interrupted == 0 { total += try warm(folder, costs, app: app, after: after) }
    return total
}
func warm(_ folder: URL, _ costs: [String: Double], app: URL, after: Bool) throws -> Int {
    guard !costs.isEmpty,
          let identifier = gameIdentifier(app),
          identifier.range(of: "^[A-Za-z0-9][A-Za-z0-9.-]{0,127}$", options: .regularExpression) != nil, !identifier.contains("..") else { return 0 }
    let tool = helper.deletingLastPathComponent().appendingPathComponent("pipeline-warm")
    var buffer = [CChar](repeating: 0, count: Int(PATH_MAX))
    guard fm.isExecutableFile(atPath: tool.path), confstr(_CS_DARWIN_USER_CACHE_DIR, &buffer, buffer.count) > 0,
          let device = MTLCreateSystemDefaultDevice() else { return 0 }
    let caches = String(cString: buffer)
    let target = URL(fileURLWithPath: caches).appendingPathComponent(identifier).appendingPathComponent("com.apple.metal")
    let marker = cache.deletingLastPathComponent().appendingPathComponent("warmed-\(identifier).json")
    let expected = ["app": identifier, "macos": ProcessInfo.processInfo.operatingSystemVersionString, "gpu": device.name]
    if !after, fm.fileExists(atPath: target.path), let saved = try? json(marker), expected.allSatisfy({ saved[$0.key] as? String == $0.value }) { return 0 }
    // Stay well within 600 s before a launch; about 120 KB of cache per pipeline.
    let remaining = after ? 3600 : 540 - Date().timeIntervalSince(started)
    let free = (try? fm.attributesOfFileSystem(forPath: caches)[.systemFreeSize] as? UInt64) ?? 0
    guard remaining > 30, free > 4 << 30 else { print("Shader warm-up left for the next session"); return 0 }
    let work = root.appendingPathComponent("tmp")
    try fm.createDirectory(at: work, withIntermediateDirectories: true)
    let selection = costs.keys.sorted { costs[$0]! == costs[$1]! ? $0 < $1 : costs[$0]! > costs[$1]! }
    let list = work.appendingPathComponent("warm-selection.json"); try save(selection, list)
    let seconds = after ? 1800 : min(300, remaining - 20)
    let feed = PipelineFeed(work.appendingPathComponent("warm-log"), Set(costs.keys))
    defer { for file in (try? fm.contentsOfDirectory(at: work, includingPropertiesForKeys: nil)) ?? [] where file.lastPathComponent.hasPrefix("warm-log-") { try? fm.removeItem(at: file) } }
    progress("warming", ["target": selection.count])
    let output = work.appendingPathComponent("warm.json"), code: Int32
    do {
        code = try run(tool, [folder.path, target.path, list.path, feed.log.path, String(Int(seconds))],
                       ["PATH": "/usr/bin:/bin", "HOME": root.appendingPathComponent("tmp/home").path], output, seconds + 75, tick: { feed.poll($0, $1) })
    } catch { if interrupted != 0 { throw error }; print("Shader warm-up stopped; it continues next session"); return 0 }
    guard code == 0, let summary = try? json(output), summary["cache"] as? String == target.path else { print("Shader warm-up skipped this time"); return 0 }
    let warmed = summary["warmed"] as? Int ?? 0
    if summary["complete"] as? Bool == true && warmed > 0 { try save(expected, marker) }
    print("Warmed \(warmed) learned pipelines for \(identifier)")
    return warmed
}
// Metal builds each archive in a working folder in the user's cache folder
// (com.apple.gpuarchiver/gpuarchiver-*) and leaves it there, about the size of the
// archive. Those a tool run made are removed once it has exited; a folder whose lock
// another process holds is left.
let archiverCache: URL? = {
    var buffer = [CChar](repeating: 0, count: Int(PATH_MAX))
    guard confstr(_CS_DARWIN_USER_CACHE_DIR, &buffer, buffer.count) > 0 else { return nil }
    return URL(fileURLWithPath: String(cString: buffer)).appendingPathComponent("com.apple.gpuarchiver")
}()
func archiverFolders() -> Set<String> {
    guard let archiverCache else { return [] }
    return Set(((try? fm.contentsOfDirectory(atPath: archiverCache.path)) ?? []).filter { $0.hasPrefix("gpuarchiver-") })
}
func removeArchiverFolders(since before: Set<String>) {
    guard let archiverCache else { return }
    for name in archiverFolders().subtracting(before) {
        let folder = archiverCache.appendingPathComponent(name)
        guard (try? folder.resourceValues(forKeys: [.isSymbolicLinkKey]).isSymbolicLink) == false else { continue }
        let lock = open(folder.appendingPathComponent("PersistentState-lock").path, O_RDWR | O_NOFOLLOW)
        if lock >= 0 { defer { close(lock) }; guard flock(lock, LOCK_EX | LOCK_NB) == 0 else { continue } }
        try? fm.removeItem(at: folder)
    }
}
// Read only bounded recipe metadata. DXMT checks the full descriptor and
// libraries before restoring a candidate.
func learnedRecipeMetadata(in directory: URL) throws -> (costs: [String: Double], modified: [String: Double]) {
    var costs: [String: Double] = [:], modified: [String: Double] = [:]
    let resourceKeys: Set<URLResourceKey> = [.isSymbolicLinkKey, .contentModificationDateKey]
    let recipes = directory.appendingPathComponent("recipes")
    guard let files = fm.enumerator(at: recipes, includingPropertiesForKeys: Array(resourceKeys), options: [.skipsSubdirectoryDescendants]) else {
        throw PreparationError(message: "Cannot read learned pipelines")
    }
    for case let file as URL in files {
        if interrupted != 0 { break }
        autoreleasepool {
            let key = file.deletingPathExtension().lastPathComponent
            guard file.pathExtension == "json", validKey(key),
                  let values = try? file.resourceValues(forKeys: resourceKeys), values.isSymbolicLink != true,
                  let data = try? json(file), let cost = data["cost_us"] as? Double, cost.isFinite, cost >= 0, cost <= 60000000 else { return }
            costs[key] = cost; modified[key] = values.contentModificationDate?.timeIntervalSince1970 ?? 0
        }
    }
    return (costs, modified)
}

func recipeWeights(costs: [String: Double], modified: [String: Double]) -> [String: Double] {
    let newest = modified.values.max() ?? 0
    var weights: [String: Double] = [:]
    for (key, cost) in costs {
        let ageInSixHourIntervals = (newest - (modified[key] ?? newest)) / 21600
        weights[key] = min(cost, 250000) * (0.25 + 0.75 * pow(2, -ageInSixHourIntervals))
    }
    return weights
}

func rankedRecipeKeys<S: Sequence>(_ keys: S, weights: [String: Double]) -> [String] where S.Element == String {
    keys.sorted { first, second in
        let a = weights[first, default: 0], b = weights[second, default: 0]
        return a == b ? first < second : a > b
    }
}

// While a session's preparation runs: how many pipelines are ready of all learned.
let preparing = root.appendingPathComponent("cache/preparing.json")
func prepare() throws {
    let original = try consolidate()
    guard fm.fileExists(atPath: original.appendingPathComponent("recipes").path) else {
        print("No learned pipelines yet"); progress("done", ["learned": 0, "ready": 0, "added": 0]); return
    }
    var lock = open(original.appendingPathComponent("write.lock").path, O_CREAT | O_RDWR | O_NOFOLLOW, 0o600)
    guard lock >= 0 && flock(lock, LOCK_EX | LOCK_NB) == 0 else { if lock >= 0 { close(lock) }; exit(75) }
    defer { close(lock) }
    defer { try? summarize(original) }
    // Archives from an earlier macOS (consolidate) serve launches until the game has closed; then
    // they're replaced: every learned pipeline is prepared again for this macOS, from scratch.
    let fromEarlierMacOS = fm.fileExists(atPath: original.appendingPathComponent(earlierMacOS).path)
    if afterSession && fromEarlierMacOS {
        try dropArchives(original)
        print("Archives from an earlier macOS removed; every learned pipeline is prepared again")
    }
    // The same, on request. The request goes once the pack is gone, so a rebuild cut short
    // resumes rather than restarts.
    let rebuildRequest = root.appendingPathComponent("cache/rebuild-shaders")
    if afterSession && fm.fileExists(atPath: rebuildRequest.path) {
        try dropArchives(original)
        try fm.removeItem(at: rebuildRequest)
        print("Rebuild requested; every learned pipeline is prepared again")
    }
    var previous = try keys(original)
    // Every way out says how many are ready now; a failure leaves the archives published so far.
    var ready = previous.count, added = 0, warmed = 0
    defer { progress("done", ["ready": ready, "added": added, "warmed": warmed]) }
    let (costs, modified) = try learnedRecipeMetadata(in: original)
    guard interrupted == 0 else { return }
    // A process killed while saving an archive leaves it half written; the game counts it.
    for file in (try? fm.contentsOfDirectory(at: original.appendingPathComponent("archives"), includingPropertiesForKeys: nil)) ?? []
        where file.lastPathComponent.hasPrefix("capture-") && file.pathExtension == "tmp" { try? fm.removeItem(at: file) }
    progress("learned", ["learned": costs.count, "ready": previous.count])
    // Archives from the earlier macOS serve this session; the preparation after it replaces them
    // and warms everything.
    if !afterSession && fromEarlierMacOS { print("Playing with archives from an earlier macOS; shader warm-up follows the session") }
    else if !afterSession { warmed = try warm(original, costs) }
    guard afterSession else {
        if let saved = try? json(report) { added = saved["added"] as? Int ?? 0; try? fm.removeItem(at: report) }
        print("The archive is prepared after the session"); return
    }
    // Every learned pipeline is prepared: the slowest to build first, and of those as
    // slow, the ones used lately (the game rewrites a recipe each session it is used).
    let weights = recipeWeights(costs: costs, modified: modified)
    func ranked<S: Sequence>(_ keys: S) -> [String] where S.Element == String {
        rankedRecipeKeys(keys, weights: weights)
    }
    let orderedKeys = ranked(costs.keys)
    // Leave room for missing recipes or libraries beyond DXMT's state limit.
    let startupSelection = Array(orderedKeys.prefix(4096))
    guard interrupted == 0 else { return }
    try? save(startupSelection, original.appendingPathComponent("startup-selection.json"))
    var pending = orderedKeys.filter { !previous.contains($0) }
    // Archives the game will not load (missing or damaged) are built again into the next batch.
    var damaged = Set<String>()
    for entry in try packEntries(original) where (try? sha(original.appendingPathComponent("archives/\(entry.hash).metallib"))) != entry.hash {
        damaged.insert(entry.hash)
    }
    try? save(["ready": ready, "learned": costs.count], preparing)
    defer { try? fm.removeItem(at: preparing) }
    let staging = root.appendingPathComponent("pipeline-staging")
    let clone = staging.appendingPathComponent("cache"), candidate = clone.appendingPathComponent(original.lastPathComponent)
    func invoke(_ mode: String, _ selection: [String]) throws -> [String: Any] {
        let list = staging.appendingPathComponent(mode + "-selection.json"); try save(selection, list)
        var env = ["PATH":"/usr/bin:/bin", "HOME":root.appendingPathComponent("tmp/home").path,
                   "DXMT_PIPELINE_CACHE_PATH":clone.path, "DXMT_PIPELINE_CACHE_NAMESPACE":namespaceBuild,
                   "DXMT_PIPELINE_CACHE_PREWARM_LIMIT":String(selection.count), "DXMT_PIPELINE_CACHE_PREWARM_MS":"180000",
                   "DXMT_PIPELINE_CACHE_MIN_COST_US":"0", "DXMT_PIPELINE_CACHE_APPEND":"1", "DXMT_PIPELINE_CACHE_SELECTION":list.path,
                   "DXMT_PIPELINE_CACHE_VERIFY_ONLY":mode == "verify" ? "1":"0"]
        let feed = mode == "prepare" ? PipelineFeed(staging.appendingPathComponent("prepare-log"), previous) : nil
        // Progress within the batch.
        let fresh = selection.filter { !previous.contains($0) }.count, readyBefore = ready, learned = costs.count
        feed?.onBuilt = { count in try? save(["ready": readyBefore + min(count, fresh), "learned": learned], preparing) }
        if let feed { env["DXMT_PIPELINE_CACHE_LOG"] = feed.log.path }
        let output = staging.appendingPathComponent(mode + ".json")
        let before = archiverFolders(); defer { removeArchiverFolders(since: before) }
        try require(try run(helper,[],env,output,270,tick:feed.map { feed in { feed.poll($0,$1) } }) == 0,"Pipeline tool failed")
        return try json(output, limit: catalogLimit)
    }
    var baselineRecipes: [String: String]?, baselineLibraries: [String: String]?, batches = 0
    // Every learned pipeline that could be built is ready for this macOS (optimizedRecord).
    var finished = false
    while interrupted == 0 {
        let entries = try packEntries(original)
        let adding = !pending.isEmpty
        let small = entries.filter { $0.keys.count < smallArchive && !damaged.contains($0.hash) }
        // Damaged archives always; small ones when there is something to merge them with.
        var rebuild = entries.filter { damaged.contains($0.hash) } + (adding || small.count > 1 ? small : [])
        guard adding || !rebuild.isEmpty else {
            if batches == 0 { print("Learned pipelines are up to date") }
            finished = true
            break
        }
        var limited: [(hash: String, keys: [String])] = [], count = 0
        for entry in rebuild where limited.isEmpty || count + entry.keys.count <= rebuildLimit { limited.append(entry); count += entry.keys.count }
        rebuild = limited
        let rebuilt = Set(rebuild.map(\.hash)), kept = entries.filter { !rebuilt.contains($0.hash) }
        let keptKeys = Set(kept.flatMap(\.keys))
        // A rebuilt archive's pipelines go first; one without a recipe can't be built again.
        let again = ranked(Set(rebuild.flatMap(\.keys)).subtracting(keptKeys).filter { costs[$0] != nil })
        var fresh: [String] = [], cost = 0.0
        for key in pending {
            if again.count + fresh.count >= batchLimit || (!fresh.isEmpty && cost + costs[key]! > batchCost) { break }
            fresh.append(key); cost += costs[key]!
        }
        let selection = again + fresh
        guard !selection.isEmpty else { break }
        guard freeBytes() > 2 << 30 else { print("Preparation skipped to preserve disk headroom"); break }
        if fm.fileExists(atPath: staging.path) { try fm.removeItem(at: staging) } // Only output that was never published.
        try fm.createDirectory(at: staging, withIntermediateDirectories: true)
        if baselineRecipes == nil {
            progress("checking")
            baselineRecipes = try inventory(original.appendingPathComponent("recipes"))
            baselineLibraries = try inventory(original.appendingPathComponent("libraries"))
        }
        try require(try run(URL(fileURLWithPath:"/bin/cp"),["-cR",cache.path,clone.path],nil,staging.appendingPathComponent("copy.log"),120) == 0,"Cache clone failed")
        if !rebuild.isEmpty {
            let path = candidate.appendingPathComponent("archive.json")
            let archives = (try json(path, limit: catalogLimit)["archives"] as? [[String: Any]] ?? []).filter { !rebuilt.contains($0["sha256"] as? String ?? "") }
            try save(["schema": 2, "archives": archives, "prepared_keys": keptKeys.sorted()], path)
            for hash in rebuilt { try? fm.removeItem(at: candidate.appendingPathComponent("archives/\(hash).metallib")) }
        }
        progress("preparing", ["target": selection.count])
        let prepared = try invoke("prepare", selection)
        try require(prepared["namespace_directory"] as? String == candidate.path && prepared["write_owner"] as? Bool == true,"Namespace or writer ownership changed")
        // A saved batch adds what the tool captured (not a pipeline finished after its
        // deadline) to the archives kept. A catalog left as it was was not saved.
        let captured = Set(prepared["captured_keys"] as? [String] ?? []), catalog = try keys(candidate)
        let late = prepared["deadline_exceeded"] as? Bool == true
        guard !captured.isEmpty, captured.isSubset(of: Set(selection)), catalog == keptKeys.union(captured) else {
            print("Archive not saved; existing cache kept"); break
        }
        // A rebuilt archive's pipelines all move to the new one, unless one failed to build.
        guard !late || Set(again).isSubset(of: captured) else { print("Preparation ran out of time; the rest is prepared after the next session"); break }
        try orderSlowestFirst(candidate, costs)
        progress("verifying", ["target": captured.count])
        let verified = try invoke("verify", captured.sorted())
        try require(verified["write_owner"] as? Bool == true && verified["verify_only"] as? Bool == true && verified["failures"] as? Int == 0 && verified["archive_failures"] as? Int == 0 && verified["prepared"] as? Int == captured.count,"Fresh-process verification failed")
        try require(try inventory(candidate.appendingPathComponent("recipes")) == baselineRecipes! && inventory(candidate.appendingPathComponent("libraries")) == baselineLibraries!,"Preparation changed learned input")
        let listed = Set(try packEntries(candidate).map { $0.hash + ".metallib" })
        for file in try fm.contentsOfDirectory(at:candidate.appendingPathComponent("archives"),includingPropertiesForKeys:nil) where file.pathExtension == "metallib" && !listed.contains(file.lastPathComponent) { try fm.removeItem(at:file) }
        // Cloning can advance the recipe directory's modification time. Stamp
        // the verified candidate's selection before publishing that folder.
        try? save(startupSelection, candidate.appendingPathComponent("startup-selection.json"))
        try require(interrupted == 0,"Preparation cancelled")
        try require(renameatx_np(AT_FDCWD,original.path,AT_FDCWD,candidate.path,UInt32(RENAME_SWAP)) == 0,"Atomic cache publication failed")
        batches += 1
        let newly = catalog.subtracting(previous).count
        previous = catalog; ready = catalog.count; added += newly
        let earlier = (try? json(report))?["added"] as? Int ?? 0
        try? save(["added": earlier + newly], report)
        try? save(["ready": ready, "learned": costs.count], preparing)
        print("Prepared and verified \(captured.count) learned pipelines; \(ready) of \(costs.count) ready")
        damaged.subtract(rebuilt)
        // Anything selected but not built (it failed, or finished past the deadline)
        // waits for the next batch or session. A batch that built none of its new ones ends the round.
        pending.removeAll { captured.contains($0) || (!late && fresh.contains($0)) }
        if !fresh.isEmpty && captured.isDisjoint(with: fresh) { break }
        // The lock held was on the folder just replaced; the next batch holds this one's.
        close(lock); lock = open(original.appendingPathComponent("write.lock").path, O_CREAT | O_RDWR | O_NOFOLLOW, 0o600)
        guard lock >= 0 && flock(lock, LOCK_EX | LOCK_NB) == 0 else { break }
    }
    if interrupted == 0 { warmed = try warm(original, costs, after: true) }
    // Recorded after the warm-up, so it names a macOS only once everything is done for it.
    if finished && interrupted == 0 { recordOptimized() }
}
// The next launch stops a preparation still running (SIGTERM; finished batches are kept).
let pidRecord = root.appendingPathComponent("cache/preparing.pid")
if afterSession {
    // Outlive the runner that started this, in a session of its own, at low priority.
    _ = setsid()
    _ = setpriority(PRIO_PROCESS, 0, 10)
    try? fm.createDirectory(at: root.appendingPathComponent("tmp/home"), withIntermediateDirectories: true)
    try? "\(getpid())\n".write(to: pidRecord, atomically: true, encoding: .utf8)
}
defer { if afterSession { try? fm.removeItem(at: pidRecord) } }
do {
    if afterSession { try prepare() } else { _ = try consolidate() }
} catch {
    print("Pipeline preparation skipped; existing cache retained: \((error as? PreparationError)?.message ?? String(describing: error))")
    if afterSession { try? fm.removeItem(at: pidRecord) }
    exit(1)
}
