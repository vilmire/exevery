import Foundation

extension ShellHTTPBridge {
    static let skippedScanDirNames: Set<String> = [
        "shadercache", "compatdata", "downloading", "workshop", "depotcache",
        "data", "paks", "content", "movies", "videos", "sound", "audio",
        "streamingassets", "bundles", ".git", "node_modules", "logs", "crashreports"
    ]

    static func libraryDirectories(
        prefixURL: URL,
        instanceURL: URL? = nil,
        includeUnlinkedVolumes: Bool = true
    ) -> [URL] {
        guard let rules = LibraryRules.bundled?.shell,
              let folder = rules.common.split(separator: "/").last else { return [] }
        let fm = FileManager.default
        var commonDirs: [URL] = []
        var seen: Set<String> = []
        func pushCommon(_ cand: URL) {
            var isDir: ObjCBool = false
            guard fm.fileExists(atPath: cand.path, isDirectory: &isDir), isDir.boolValue else { return }
            let std = cand.standardizedFileURL.path
            if !seen.contains(std) {
                seen.insert(std)
                commonDirs.append(cand)
            }
        }
        func scanRootForCommon(_ root: URL) {
            var isDir: ObjCBool = false
            guard fm.fileExists(atPath: root.path, isDirectory: &isDir), isDir.boolValue else { return }
            if root.lastPathComponent.lowercased() == folder {
                pushCommon(root)
            }
            for rel in rules.search {
                pushCommon(root.appendingPathComponent(rel, isDirectory: true))
            }
        }

        for path in rules.installed {
            pushCommon(prefixURL.appendingPathComponent(path, isDirectory: true))
        }

        let dosdevices = prefixURL.appendingPathComponent("dosdevices", isDirectory: true)
        for letter in "defghijklmnopqrstuvwxy" {
            let link = dosdevices.appendingPathComponent("\(letter):")
            let resolved = link.resolvingSymlinksInPath()
            if resolved.path != "/" {
                scanRootForCommon(resolved)
            }
        }

        for path in rules.indexes {
            let vdf = prefixURL.appendingPathComponent(path)
            if let text = try? String(contentsOf: vdf, encoding: .utf8) {
                for rawLine in text.components(separatedBy: .newlines) {
                    let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
                    guard trimmed.lowercased().hasPrefix("\"\(rules.indexField)\"") else { continue }
                    let parts = trimmed.split(separator: "\"", omittingEmptySubsequences: false).map(String.init)
                    guard parts.count >= 4 else { continue }
                    let rawVal = parts[3].replacingOccurrences(of: "\\\\", with: "\\")
                    if rawVal.hasPrefix("/") {
                        scanRootForCommon(URL(fileURLWithPath: rawVal, isDirectory: true))
                    } else if rawVal.count >= 2 {
                        let chars = Array(rawVal)
                        if chars[1] == ":", let driveChar = chars[0].lowercased().first {
                            let rest = String(chars.dropFirst(2))
                                .trimmingCharacters(in: CharacterSet(charactersIn: "/\\"))
                                .replacingOccurrences(of: "\\", with: "/")
                            let link = dosdevices.appendingPathComponent("\(driveChar):").resolvingSymlinksInPath()
                            if link.path != "/" {
                                let target = rest.isEmpty ? link : link.appendingPathComponent(rest, isDirectory: true)
                                scanRootForCommon(target)
                            }
                        }
                    }
                }
            }
        }

        let resolvedInstanceURL: URL? = instanceURL ?? {
            let parent = prefixURL.deletingLastPathComponent()
            if prefixURL.lastPathComponent == "prefix-arm64-fex" {
                return parent
            }
            return nil
        }()
        if let inst = resolvedInstanceURL {
            let recipeURL = inst.appendingPathComponent("compatibility-recipe.json")
            if let data = try? Data(contentsOf: recipeURL),
               let obj = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
               let wd = obj["workingDir"] as? String, !wd.isEmpty {
                let wdURL = URL(fileURLWithPath: wd, isDirectory: true)
                scanRootForCommon(wdURL)
                var cur = wdURL
                for _ in 0..<4 {
                    if cur.lastPathComponent.lowercased() == folder {
                        pushCommon(cur)
                        break
                    }
                    let next = cur.deletingLastPathComponent()
                    if next.path == cur.path || next.path == "/" { break }
                    cur = next
                }
            }
        }

        guard includeUnlinkedVolumes else { return commonDirs }
        let volumesRoot = externalVolumesRootURL()
        if let volItems = try? fm.contentsOfDirectory(at: volumesRoot, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) {
            for vol in volItems where !isExcludedSystemOrDmgVolumeName(vol.lastPathComponent) {
                scanRootForCommon(vol)
                if let sub1Items = try? fm.contentsOfDirectory(at: vol, includingPropertiesForKeys: [.isDirectoryKey], options: [.skipsHiddenFiles]) {
                    for sub1 in sub1Items {
                        var isDir: ObjCBool = false
                        guard fm.fileExists(atPath: sub1.path, isDirectory: &isDir), isDir.boolValue else { continue }
                        if Self.skippedScanDirNames.contains(sub1.lastPathComponent.lowercased()) { continue }
                        scanRootForCommon(sub1)
                    }
                }
            }
        }

        return commonDirs
    }
}
