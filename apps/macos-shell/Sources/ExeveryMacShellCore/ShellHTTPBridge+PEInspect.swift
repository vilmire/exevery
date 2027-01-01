import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    public static func inspectPEExecutableMetadata(atPath path: String) -> [String: Any] {
        peIconCacheLock.lock()
        if let cached = peMetadataCache[path] {
            peIconCacheLock.unlock()
            return cached
        }
        peIconCacheLock.unlock()

        guard let handle = FileHandle(forReadingAtPath: path) else {
            return [
                "architecture": "unknown",
                "is_64bit": false,
                "imported_graphics_dlls": [] as [String]
            ]
        }
        defer { try? handle.close() }
        let data = (try? handle.read(upToCount: 512 * 1024)) ?? Data()
        guard data.count >= 64, data[0] == 0x4D, data[1] == 0x5A else {
            return [
                "architecture": "unknown",
                "is_64bit": false,
                "imported_graphics_dlls": [] as [String]
            ]
        }
        let peOffset = Int(data[0x3C]) | (Int(data[0x3D]) << 8) | (Int(data[0x3E]) << 16) | (Int(data[0x3F]) << 24)
        let is64Bit: Bool
        let architecture: String
        if peOffset <= 0 || peOffset + 6 > data.count ||
            data[peOffset] != 0x50 || data[peOffset + 1] != 0x45 || data[peOffset + 2] != 0 || data[peOffset + 3] != 0 {
            let result: [String: Any] = [
                "architecture": "dos_16bit",
                "is_64bit": false,
                "imported_graphics_dlls": [] as [String]
            ]
            peIconCacheLock.lock()
            peMetadataCache[path] = result
            peIconCacheLock.unlock()
            return result
        }
        let machine = UInt16(data[peOffset + 4]) | (UInt16(data[peOffset + 5]) << 8)
        switch machine {
        case 0x8664, 0xAA64:
            is64Bit = true
            architecture = "x86_64"
        case 0x014C:
            is64Bit = false
            architecture = "x86_32"
        default:
            is64Bit = false
            architecture = "unknown"
        }

        let lowerASCII = String(decoding: data, as: UTF8.self).lowercased()
        let probes = [
            "d3d12.dll", "d3d11.dll", "d3d10.dll", "d3d10_1.dll", "dxgi.dll",
            "d3d9.dll", "d3d8.dll", "ddraw.dll", "vulkan-1.dll", "opengl32.dll", "glide2x.dll"
        ]
        let imported = probes.filter { lowerASCII.contains($0) }
        let result: [String: Any] = [
            "architecture": architecture,
            "is_64bit": is64Bit,
            "imported_graphics_dlls": imported
        ]
        peIconCacheLock.lock()
        peMetadataCache[path] = result
        peIconCacheLock.unlock()
        return result
    }

    func resolveWindowsOrGuestPathToHostPath(
        rawPath: String,
        instanceURL: URL,
        prefixPath: String
    ) -> String? {
        let trimmed = rawPath.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let fm = FileManager.default
        let normalized = trimmed.replacingOccurrences(of: "\\", with: "/")

        let preferBetterIconSibling: (String) -> String = { candidatePath in
            let url = URL(fileURLWithPath: candidatePath)
            if let name = LibraryRules.bundled?.shell.siblings[url.lastPathComponent.lowercased()] {
                let sibling = url.deletingLastPathComponent().appendingPathComponent(name).path
                if fm.fileExists(atPath: sibling) {
                    return sibling
                }
            }
            return candidatePath
        }

        if normalized.count >= 3,
           let first = normalized.first,
           first.isLetter,
           normalized[normalized.index(normalized.startIndex, offsetBy: 1)] == ":",
           normalized[normalized.index(normalized.startIndex, offsetBy: 2)] == "/" {
            let driveLetter = String(first).lowercased()
            let rel = String(normalized.dropFirst(3))
            if driveLetter == "c" {
                let drive = URL(fileURLWithPath: prefixPath, isDirectory: true)
                    .appendingPathComponent("drive_c", isDirectory: true)
                let cCandidate = drive.appendingPathComponent(rel).path
                if fm.fileExists(atPath: cCandidate) {
                    return preferBetterIconSibling(cCandidate)
                }
                if let linked = WineLinkedPath.resolve(rel, drive: drive) {
                    return preferBetterIconSibling(linked)
                }
            }
            let prefixURL = URL(fileURLWithPath: prefixPath, isDirectory: true)
            let dosLink = prefixURL
                .appendingPathComponent("dosdevices", isDirectory: true)
                .appendingPathComponent("\(driveLetter):")
                .resolvingSymlinksInPath()
            let dosCandidate = dosLink.appendingPathComponent(rel).path
            if fm.fileExists(atPath: dosCandidate) {
                return preferBetterIconSibling(dosCandidate)
            }
            if let recipeData = try? Data(contentsOf: instanceURL.appendingPathComponent("compatibility-recipe.json")),
               let recipeObj = (try? JSONSerialization.jsonObject(with: recipeData)) as? [String: Any],
               let wd = recipeObj["workingDir"] as? String, !wd.isEmpty {
                let wdURL = URL(fileURLWithPath: wd, isDirectory: true)
                let wdCand = wdURL.appendingPathComponent(rel).path
                if fm.fileExists(atPath: wdCand) {
                    return preferBetterIconSibling(wdCand)
                }
                let exeBase = URL(fileURLWithPath: rel).lastPathComponent
                if !exeBase.isEmpty {
                    let directInWd = wdURL.appendingPathComponent(exeBase).path
                    if fm.fileExists(atPath: directInWd) {
                        return preferBetterIconSibling(directInWd)
                    }
                }
            }
            let lowerRel = rel.lowercased()
            let relUnderCommon: String = {
                if let common = LibraryRules.bundled?.shell.common, let range = lowerRel.range(of: common) {
                    return String(rel[range.upperBound...])
                }
                return rel
            }()
            for commonDir in Self.libraryDirectories(prefixURL: prefixURL, instanceURL: instanceURL) {
                let cand = commonDir.appendingPathComponent(relUnderCommon).path
                if fm.fileExists(atPath: cand) {
                    return preferBetterIconSibling(cand)
                }
            }
        }

        if let markerRange = normalized.range(of: "/shared/primary-asset/") {
            let rel = String(normalized[markerRange.upperBound...])
            if !rel.isEmpty {
                let sharedCandidate = instanceURL
                    .appendingPathComponent("shared/primary-asset", isDirectory: true)
                    .appendingPathComponent(rel)
                    .path
                if fm.fileExists(atPath: sharedCandidate) {
                    return preferBetterIconSibling(sharedCandidate)
                }
                if !Self.instanceUsesPrivateKnownFolders(instanceURL: instanceURL),
               let rawSrc = try? String(contentsOf: instanceURL.appendingPathComponent("source-folder.txt"), encoding: .utf8) {
                    let trimmedSrc = rawSrc.trimmingCharacters(in: .whitespacesAndNewlines)
                    if !trimmedSrc.isEmpty {
                        let srcCandidate = URL(fileURLWithPath: trimmedSrc, isDirectory: true)
                            .appendingPathComponent(rel)
                            .path
                        if fm.fileExists(atPath: srcCandidate) {
                            return preferBetterIconSibling(srcCandidate)
                        }
                    }
                }
            }
        }

        if normalized.hasPrefix("/"), fm.fileExists(atPath: normalized) {
            return preferBetterIconSibling(normalized)
        }
        return nil
    }

    public func resolveHostExecutablePath(
        instanceURL: URL,
        registrationID: String? = nil,
        allowDirectoryScan: Bool = true
    ) -> String? {
        let fm = FileManager.default
        var prefixPath = Self.hostMetalPrefixPath(instanceURL: instanceURL, instance: nil)
        var profileSlug = ""
        var storePreset = ""
        if let instData = try? Data(contentsOf: instanceURL.appendingPathComponent("instance.json")),
           let instObj = try? JSONSerialization.jsonObject(with: instData) as? [String: Any] {
            prefixPath = Self.hostMetalPrefixPath(instanceURL: instanceURL, instance: instObj)
            profileSlug = (instObj["profile_slug"] as? String) ?? ""
            if let cfg = instObj["container_config"] as? [String: Any],
               let sp = cfg["store_preset"] as? String {
                storePreset = sp
            }
        }

        if let regData = try? Data(contentsOf: instanceURL.appendingPathComponent("registrations.json")),
           let regObj = try? JSONSerialization.jsonObject(with: regData) as? [String: Any],
           let regs = regObj["registrations"] as? [[String: Any]],
           !regs.isEmpty {
            if let requestedID = registrationID?.trimmingCharacters(in: .whitespacesAndNewlines),
               !requestedID.isEmpty,
               let matchedReg = regs.first(where: { ($0["id"] as? String) == requestedID }),
               let targetPath = (matchedReg["path"] as? String) ?? (matchedReg["target_path"] as? String),
               let resolved = resolveWindowsOrGuestPathToHostPath(rawPath: targetPath, instanceURL: instanceURL, prefixPath: prefixPath) {
                return resolved
            }
            let primaryID = (regObj["primary_registration_id"] as? String) ?? "main"
            if let primaryReg = regs.first(where: { ($0["id"] as? String) == primaryID }) ?? regs.first,
               let targetPath = (primaryReg["path"] as? String) ?? (primaryReg["target_path"] as? String),
               let resolved = resolveWindowsOrGuestPathToHostPath(rawPath: targetPath, instanceURL: instanceURL, prefixPath: prefixPath) {
                return resolved
            }
        }

        if let rel = folderPrimaryAssetEntrypoint(instanceURL: instanceURL, allowDirectoryScan: allowDirectoryScan), !rel.isEmpty {
            let primaryCandidate = instanceURL
                .appendingPathComponent("shared/primary-asset", isDirectory: true)
                .appendingPathComponent(rel)
            if fm.fileExists(atPath: primaryCandidate.path) {
                return primaryCandidate.path
            }
            if !Self.instanceUsesPrivateKnownFolders(instanceURL: instanceURL),
               let rawSrc = try? String(contentsOf: instanceURL.appendingPathComponent("source-folder.txt"), encoding: .utf8) {
                let trimmedSrc = rawSrc.trimmingCharacters(in: .whitespacesAndNewlines)
                if !trimmedSrc.isEmpty {
                    let srcCandidate = URL(fileURLWithPath: trimmedSrc, isDirectory: true).appendingPathComponent(rel)
                    if fm.fileExists(atPath: srcCandidate.path) {
                        return srcCandidate.path
                    }
                }
            }
        }

        let effectivePreset = !storePreset.isEmpty ? storePreset : profileSlug
        let driveC = URL(fileURLWithPath: prefixPath, isDirectory: true).appendingPathComponent("drive_c", isDirectory: true)
        let storeFallbacks = LibraryRules.bundled?.shell.clients.first(where: { $0.id == effectivePreset })?.paths ?? []
        for rel in storeFallbacks {
            let candidate = driveC.appendingPathComponent(rel).path
            if fm.fileExists(atPath: candidate) {
                return candidate
            }
        }
        return nil
    }
}
