import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    public static func classifyUnicodeNormalization(_ text: String) -> String {
        if text.unicodeScalars.allSatisfy({ $0.isASCII }) {
            return "ASCII"
        }
        let nfc = text.precomposedStringWithCanonicalMapping
        let nfd = text.decomposedStringWithCanonicalMapping
        if text == nfd && text != nfc {
            return "NFD"
        }
        return "NFC"
    }

    /// What a compatibility report needs to know of a PE file: its attributes, header
    /// summary, imports, resource languages, version strings and notable strings.
    public static func inspectPEBlueprint(atPath path: String, relativePath: String) -> [String: Any] {
        let fm = FileManager.default
        let scrubbedRel = scrubSupportReportText(relativePath)
        let attrs = (try? fm.attributesOfItem(atPath: path)) ?? [:]
        let perms = (attrs[.posixPermissions] as? NSNumber)?.intValue ?? 0o644
        let modeString = String(format: "%04o", perms & 0o7777)
        let isReadOnly = (perms & 0o200) == 0
        let unicodeNorm = classifyUnicodeNormalization(relativePath)

        guard let data = try? Data(contentsOf: URL(fileURLWithPath: path), options: .mappedIfSafe) else {
            return [
                "relativePath": scrubbedRel,
                "byteSize": 0,
                "sha256": "",
                "mode": modeString,
                "isReadOnly": isReadOnly,
                "unicodeNormalization": unicodeNorm,
                "peFormat": "unknown",
                "machine": "0x0000",
                "subsystem": 0,
                "linkerVersion": "0.0",
                "osVersion": "0.0",
                "entryPointRVA": 0,
                "importedDlls": [] as [String],
                "importedSymbolsSample": [] as [String],
                "resourceLcids": [] as [String],
                "versionStrings": [:] as [String: String],
                "notableStrings": [] as [String]
            ]
        }

        let byteSize = data.count
        let digest = SHA256.hash(data: data)
        let sha256Hex = digest.map { String(format: "%02x", $0) }.joined()

        func u8(_ offset: Int) -> UInt8? {
            guard offset >= 0, offset < data.count else { return nil }
            return data[offset]
        }
        func u16(_ offset: Int) -> UInt16? {
            guard offset >= 0, offset + 2 <= data.count else { return nil }
            return UInt16(data[offset]) | (UInt16(data[offset + 1]) << 8)
        }
        func u32(_ offset: Int) -> UInt32? {
            guard offset >= 0, offset + 4 <= data.count else { return nil }
            return UInt32(data[offset])
                | (UInt32(data[offset + 1]) << 8)
                | (UInt32(data[offset + 2]) << 16)
                | (UInt32(data[offset + 3]) << 24)
        }
        func u64(_ offset: Int) -> UInt64? {
            guard let lo = u32(offset), let hi = u32(offset + 4) else { return nil }
            return UInt64(lo) | (UInt64(hi) << 32)
        }
        func readNullTerminatedASCII(at offset: Int, maxLen: Int = 256) -> String? {
            guard offset >= 0, offset < data.count else { return nil }
            let endLimit = min(offset + maxLen, data.count)
            var bytes: [UInt8] = []
            var idx = offset
            while idx < endLimit {
                let b = data[idx]
                if b == 0 { break }
                if b < 0x20 || b > 0x7E { return nil }
                bytes.append(b)
                idx += 1
            }
            guard !bytes.isEmpty else { return nil }
            return String(bytes: bytes, encoding: .ascii)
        }

        var peFormat = "unknown"
        var machineHex = "0x0000"
        var machineCode = 0
        var subsystemCode = 0
        var linkerVersion = "0.0"
        var osVersion = "0.0"
        var entryPointRVA = 0
        var importedDlls: [String] = []
        var importedDllSet: Set<String> = []
        var importedSymbolsSample: [String] = []
        var importedSymbolSet: Set<String> = []
        var resourceLcids: [String] = []
        var resourceLcidSet: Set<String> = []

        func addImportedDll(_ rawName: String) {
            let trimmed = rawName.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty else { return }
            let lower = trimmed.lowercased()
            guard lower.hasSuffix(".dll") || lower.hasSuffix(".drv") || lower.hasSuffix(".exe") || lower.hasSuffix(".ocx") else {
                return
            }
            if !importedDllSet.contains(lower) {
                importedDllSet.insert(lower)
                importedDlls.append(lower)
            }
        }

        func addImportedSymbol(_ rawSym: String) {
            let trimmed = rawSym.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !trimmed.isEmpty, importedSymbolsSample.count < 64 else { return }
            if !importedSymbolSet.contains(trimmed) {
                importedSymbolSet.insert(trimmed)
                importedSymbolsSample.append(trimmed)
            }
        }

        func addResourceLcid(_ lcidValue: UInt32) {
            guard lcidValue > 0 && lcidValue <= 0xFFFF else { return }
            let formatted = String(format: "0x%04x", lcidValue)
            if !resourceLcidSet.contains(formatted) {
                resourceLcidSet.insert(formatted)
                resourceLcids.append(formatted)
            }
        }

        if u16(0) == 0x5A4D, let peOff32 = u32(0x3C) {
            let peOff = Int(peOff32)
            if u32(peOff) == 0x00004550,
               let machine = u16(peOff + 4),
               let numSections = u16(peOff + 6),
               let optHeaderSize = u16(peOff + 20) {
                machineCode = Int(machine)
                machineHex = String(format: "0x%04x", machine)
                let optOff = peOff + 24
                if let magic = u16(optOff) {
                    if magic == 0x010B {
                        peFormat = "PE32"
                    } else if magic == 0x020B {
                        peFormat = "PE32+"
                    } else {
                        peFormat = (machine == 0x8664 || machine == 0xAA64) ? "PE32+" : "PE32"
                    }
                    let majLinker = u8(optOff + 2) ?? 0
                    let minLinker = u8(optOff + 3) ?? 0
                    linkerVersion = "\(majLinker).\(minLinker)"
                    if let ep = u32(optOff + 16) {
                        entryPointRVA = Int(ep)
                    }
                    let majOS = u16(optOff + 40) ?? 0
                    let minOS = u16(optOff + 42) ?? 0
                    osVersion = "\(majOS).\(minOS)"
                    if let subsys = u16(optOff + 68) {
                        subsystemCode = Int(subsys)
                    }

                    struct PESection {
                        let vAddr: UInt32
                        let span: UInt32
                        let rawPtr: UInt32
                    }
                    var sections: [PESection] = []
                    let secTableOff = optOff + Int(optHeaderSize)
                    for i in 0..<min(Int(numSections), 96) {
                        let sOff = secTableOff + i * 40
                        guard let vSize = u32(sOff + 8),
                              let vAddr = u32(sOff + 12),
                              let rawSize = u32(sOff + 16),
                              let rawPtr = u32(sOff + 20)
                        else { break }
                        let span = max(vSize, rawSize)
                        if span > 0 {
                            sections.append(PESection(vAddr: vAddr, span: span, rawPtr: rawPtr))
                        }
                    }

                    func rvaToOffset(_ rva: UInt32) -> Int? {
                        guard rva > 0 else { return nil }
                        for sec in sections {
                            if rva >= sec.vAddr && rva < sec.vAddr &+ sec.span {
                                let off = Int(sec.rawPtr) + Int(rva - sec.vAddr)
                                if off >= 0 && off < data.count {
                                    return off
                                }
                            }
                        }
                        if Int(rva) < data.count {
                            return Int(rva)
                        }
                        return nil
                    }

                    let ddOff = optOff + (magic == 0x020B ? 112 : 96)
                    // Import directory (entry 1).
                    if let importRVA = u32(ddOff + 8), importRVA > 0,
                       let importBase = rvaToOffset(importRVA) {
                        for descIdx in 0..<256 {
                            let descOff = importBase + descIdx * 20
                            guard let origFirstThunk = u32(descOff),
                                  let nameRVA = u32(descOff + 12),
                                  let firstThunk = u32(descOff + 16)
                            else { break }
                            if origFirstThunk == 0 && nameRVA == 0 && firstThunk == 0 {
                                break
                            }
                            if nameRVA > 0,
                               let nameOff = rvaToOffset(nameRVA),
                               let dllName = readNullTerminatedASCII(at: nameOff, maxLen: 128) {
                                addImportedDll(dllName)
                            }
                            let thunkRVA = origFirstThunk != 0 ? origFirstThunk : firstThunk
                            if thunkRVA > 0, let thunkBase = rvaToOffset(thunkRVA) {
                                if magic == 0x020B {
                                    for tIdx in 0..<128 {
                                        guard let thunkVal = u64(thunkBase + tIdx * 8), thunkVal != 0 else { break }
                                        if (thunkVal & 0x8000_0000_0000_0000) == 0 {
                                            let hintNameRVA = UInt32(truncatingIfNeeded: thunkVal & 0x7FFF_FFFF)
                                            if let hnOff = rvaToOffset(hintNameRVA),
                                               let sym = readNullTerminatedASCII(at: hnOff + 2, maxLen: 128) {
                                                addImportedSymbol(sym)
                                            }
                                        }
                                    }
                                } else {
                                    for tIdx in 0..<128 {
                                        guard let thunkVal = u32(thunkBase + tIdx * 4), thunkVal != 0 else { break }
                                        if (thunkVal & 0x8000_0000) == 0 {
                                            let hintNameRVA = thunkVal & 0x7FFF_FFFF
                                            if let hnOff = rvaToOffset(hintNameRVA),
                                               let sym = readNullTerminatedASCII(at: hnOff + 2, maxLen: 128) {
                                                addImportedSymbol(sym)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // Resource directory (entry 2).
                    if let rsrcRVA = u32(ddOff + 16), rsrcRVA > 0,
                       let rsrcBase = rvaToOffset(rsrcRVA) {
                        func dirEntries(at dirOff: Int) -> [(idOrName: UInt32, offsetToData: UInt32)] {
                            guard dirOff >= 0, dirOff + 16 <= data.count,
                                  let named = u16(dirOff + 12),
                                  let idCount = u16(dirOff + 14)
                            else { return [] }
                            let total = min(Int(named) + Int(idCount), 128)
                            var entries: [(UInt32, UInt32)] = []
                            for i in 0..<total {
                                let eOff = dirOff + 16 + i * 8
                                guard let idOrName = u32(eOff),
                                      let offsetToData = u32(eOff + 4)
                                else { break }
                                entries.append((idOrName, offsetToData))
                            }
                            return entries
                        }

                        for typeEntry in dirEntries(at: rsrcBase) where (typeEntry.offsetToData & 0x8000_0000) != 0 {
                            let nameDirOff = rsrcBase + Int(typeEntry.offsetToData & 0x7FFF_FFFF)
                            for nameEntry in dirEntries(at: nameDirOff) where (nameEntry.offsetToData & 0x8000_0000) != 0 {
                                let langDirOff = rsrcBase + Int(nameEntry.offsetToData & 0x7FFF_FFFF)
                                for langEntry in dirEntries(at: langDirOff) where (langEntry.idOrName & 0x8000_0000) == 0 {
                                    addResourceLcid(langEntry.idOrName & 0xFFFF)
                                }
                            }
                        }
                    }
                }
            } else {
                peFormat = "DOS_16BIT"
            }
        }

        // Also look for known DLL names, in case the import table is packed.
        let sampleWindow = data.count > 4 * 1024 * 1024 ? data.prefix(4 * 1024 * 1024) : data[...]
        let lowerASCII = String(decoding: sampleWindow, as: UTF8.self).lowercased()
        let knownDllProbes = [
            "ddraw.dll", "d3d8.dll", "d3d9.dll", "d3d10.dll", "d3d10_1.dll", "d3d11.dll", "d3d12.dll",
            "dxgi.dll", "dsound.dll", "winmm.dll", "msvfw32.dll", "quartz.dll", "imm32.dll", "wing32.dll",
            "binkw32.dll", "smackw32.dll", "dinput.dll", "dinput8.dll", "opengl32.dll", "vulkan-1.dll",
            "glide2x.dll", "kernel32.dll", "user32.dll", "gdi32.dll", "advapi32.dll", "shell32.dll",
            "ole32.dll", "oleaut32.dll", "comctl32.dll", "comdlg32.dll", "wsock32.dll", "ws2_32.dll"
        ]
        for probe in knownDllProbes where lowerASCII.contains(probe) {
            addImportedDll(probe)
        }

        // VS_VERSION_INFO strings (UTF-16LE and ASCII) and StringFileInfo languages.
        let versionKeys = [
            "OriginalFilename",
            "ProductName",
            "InternalName",
            "FileDescription",
            "CompanyName",
            "FileVersion",
            "ProductVersion"
        ]
        var versionStrings: [String: String] = [:]
        for key in versionKeys {
            if let val = extractUTF16VersionValue(in: sampleWindow, key: key) ?? extractASCIIVersionValue(in: sampleWindow, key: key) {
                let scrubbedVal = scrubSupportReportText(val)
                if !scrubbedVal.isEmpty {
                    versionStrings[key] = scrubbedVal
                }
            }
        }
        if let sfiLcid = extractUTF16StringFileInfoLCID(in: sampleWindow) {
            addResourceLcid(sfiLcid)
        }

        let extracted = extractNotableBinaryStrings(from: sampleWindow)
        var charsetIndicators: [String] = ["ASCII"]
        if !versionStrings.isEmpty {
            charsetIndicators.append("UTF-16LE")
        }
        if resourceLcids.contains("0x0412") || extracted.hasKoreanCP949 {
            charsetIndicators.append("CP949")
            if !resourceLcids.contains("0x0412") && extracted.hasKoreanCP949 {
                addResourceLcid(0x0412)
            }
        }
        if resourceLcids.contains("0x0411") {
            charsetIndicators.append("Shift-JIS")
        }

        return [
            "relativePath": scrubbedRel,
            "byteSize": byteSize,
            "sha256": sha256Hex,
            "mode": modeString,
            "isReadOnly": isReadOnly,
            "unicodeNormalization": unicodeNorm,
            "peFormat": peFormat,
            "machine": machineHex,
            "machineCode": machineCode,
            "subsystem": subsystemCode,
            "linkerVersion": linkerVersion,
            "osVersion": osVersion,
            "entryPointRVA": entryPointRVA,
            "importedDlls": importedDlls,
            "importedSymbolsSample": importedSymbolsSample,
            "resourceLcids": resourceLcids,
            "versionStrings": versionStrings,
            "charsetIndicators": charsetIndicators,
            "notableStrings": extracted.notableStrings,
            "driveLetterPaths": extracted.driveLetterPaths,
            "referencedFiles": extracted.referencedFiles,
            "registryKeys": extracted.registryKeys
        ]
    }

    static func extractUTF16VersionValue(in data: Data, key: String) -> String? {
        var pattern: [UInt8] = []
        for scalar in key.utf16 {
            pattern.append(UInt8(truncatingIfNeeded: scalar))
            pattern.append(UInt8(truncatingIfNeeded: scalar >> 8))
        }
        pattern.append(0)
        pattern.append(0)
        let patternData = Data(pattern)
        guard let range = data.range(of: patternData) else { return nil }
        var cursor = range.upperBound
        // Skip the zero words used for alignment (up to 8 bytes).
        var skipped = 0
        while cursor + 2 <= data.endIndex && skipped < 8 && data[cursor] == 0 && data[cursor + 1] == 0 {
            cursor += 2
            skipped += 2
        }
        var units: [UInt16] = []
        while cursor + 2 <= data.endIndex && units.count < 128 {
            let u = UInt16(data[cursor]) | (UInt16(data[cursor + 1]) << 8)
            if u == 0 { break }
            if u < 0x20 { return nil }
            units.append(u)
            cursor += 2
        }
        guard !units.isEmpty else { return nil }
        return String(utf16CodeUnits: units, count: units.count).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    static func extractASCIIVersionValue(in data: Data, key: String) -> String? {
        guard let keyData = (key + "=").data(using: .utf8),
              let range = data.range(of: keyData) else { return nil }
        var cursor = range.upperBound
        var bytes: [UInt8] = []
        while cursor < data.endIndex && bytes.count < 128 {
            let b = data[cursor]
            if b == 0 || b == 0x0A || b == 0x0D { break }
            if b < 0x20 || b > 0x7E { break }
            bytes.append(b)
            cursor += 1
        }
        guard !bytes.isEmpty else { return nil }
        return String(bytes: bytes, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    static func extractUTF16StringFileInfoLCID(in data: Data) -> UInt32? {
        let marker = "StringFileInfo"
        var pattern: [UInt8] = []
        for scalar in marker.utf16 {
            pattern.append(UInt8(truncatingIfNeeded: scalar))
            pattern.append(UInt8(truncatingIfNeeded: scalar >> 8))
        }
        pattern.append(0)
        pattern.append(0)
        guard let range = data.range(of: Data(pattern)) else { return nil }
        let searchEnd = min(range.upperBound + 64, data.endIndex)
        var cursor = range.upperBound
        while cursor + 16 <= searchEnd {
            var hexChars: [Character] = []
            for i in 0..<8 {
                let lo = data[cursor + i * 2]
                let hi = data[cursor + i * 2 + 1]
                guard hi == 0,
                      (lo >= 0x30 && lo <= 0x39) || (lo >= 0x41 && lo <= 0x46) || (lo >= 0x61 && lo <= 0x66)
                else {
                    hexChars.removeAll()
                    break
                }
                hexChars.append(Character(UnicodeScalar(lo)))
            }
            if hexChars.count == 8 {
                let lcidHex = String(hexChars.prefix(4))
                if let val = UInt32(lcidHex, radix: 16), val > 0 {
                    return val
                }
            }
            cursor += 2
        }
        return nil
    }

    static func extractNotableBinaryStrings(
        from data: Data
    ) -> (notableStrings: [String], driveLetterPaths: [String], referencedFiles: [String], registryKeys: [String], hasKoreanCP949: Bool) {
        var candidateStrings: [String] = []
        var hasKoreanCP949 = false

        // Printable ASCII / high-byte runs of at least 4 characters.
        let cp949Encoding = CFStringConvertEncodingToNSStringEncoding(CFStringEncoding(0x0422))
        var run: [UInt8] = []
        var highByteCount = 0
        func flushRun() {
            defer {
                run.removeAll(keepingCapacity: true)
                highByteCount = 0
            }
            guard run.count >= 4 && run.count <= 260 else { return }
            if highByteCount == 0 {
                if let s = String(bytes: run, encoding: .ascii) {
                    candidateStrings.append(s)
                }
            } else {
                let runData = Data(run)
                if let utf8 = String(data: runData, encoding: .utf8) {
                    candidateStrings.append(utf8)
                    if utf8.unicodeScalars.contains(where: { $0.value >= 0xAC00 && $0.value <= 0xD7A3 }) {
                        hasKoreanCP949 = true
                    }
                } else if let cp949 = NSString(data: runData, encoding: cp949Encoding) as String? {
                    candidateStrings.append(cp949)
                    if cp949.unicodeScalars.contains(where: { $0.value >= 0xAC00 && $0.value <= 0xD7A3 }) {
                        hasKoreanCP949 = true
                    }
                }
            }
        }

        for b in data {
            if (b >= 0x20 && b <= 0x7E) || b >= 0x81 {
                run.append(b)
                if b >= 0x81 { highByteCount += 1 }
                if run.count >= 260 { flushRun() }
            } else {
                if !run.isEmpty { flushRun() }
            }
        }
        if !run.isEmpty { flushRun() }

        // Printable UTF-16LE runs of at least 4 characters.
        var u16Run: [UInt16] = []
        var idx = data.startIndex
        while idx + 1 < data.endIndex {
            let word = UInt16(data[idx]) | (UInt16(data[idx + 1]) << 8)
            if (word >= 0x20 && word <= 0x7E) || (word >= 0xAC00 && word <= 0xD7A3) || (word >= 0x3040 && word <= 0x30FF) {
                u16Run.append(word)
                if word >= 0xAC00 && word <= 0xD7A3 {
                    hasKoreanCP949 = true
                }
                if u16Run.count >= 200 {
                    candidateStrings.append(String(utf16CodeUnits: u16Run, count: u16Run.count))
                    u16Run.removeAll(keepingCapacity: true)
                }
            } else {
                if u16Run.count >= 4 {
                    candidateStrings.append(String(utf16CodeUnits: u16Run, count: u16Run.count))
                }
                u16Run.removeAll(keepingCapacity: true)
            }
            idx += 2
        }
        if u16Run.count >= 4 {
            candidateStrings.append(String(utf16CodeUnits: u16Run, count: u16Run.count))
        }

        let driveRegex = try? NSRegularExpression(pattern: #"\b[A-Za-z]:[\\/][A-Za-z0-9_.\-\s\\/가-힣]+"#, options: [])
        let fileRegex = try? NSRegularExpression(pattern: #"[A-Za-z0-9_.\-\\/가-힣]+\.(?:exe|dll|ini|cfg|dat|fld|wlk|opt)\b"#, options: [.caseInsensitive])
        let regRegex = try? NSRegularExpression(pattern: #"(?:HKEY_[A-Za-z0-9_\\]+|HKLM\\[A-Za-z0-9_.\-\s\\]+|HKCU\\[A-Za-z0-9_.\-\s\\]+|Software\\[A-Za-z0-9_.\-\s\\]+)"#, options: [.caseInsensitive])

        var notableStrings: [String] = []
        var notableSet: Set<String> = []
        var driveLetterPaths: [String] = []
        var driveSet: Set<String> = []
        var referencedFiles: [String] = []
        var fileSet: Set<String> = []
        var registryKeys: [String] = []
        var regSet: Set<String> = []

        func addNotable(_ raw: String) {
            let scrubbed = scrubSupportReportText(raw.trimmingCharacters(in: .whitespacesAndNewlines))
            guard !scrubbed.isEmpty, notableStrings.count < 128 else { return }
            if !notableSet.contains(scrubbed) {
                notableSet.insert(scrubbed)
                notableStrings.append(scrubbed)
            }
        }

        for cand in candidateStrings {
            let nsRange = NSRange(cand.startIndex..., in: cand)
            if let matches = driveRegex?.matches(in: cand, options: [], range: nsRange) {
                for m in matches {
                    if let r = Range(m.range, in: cand) {
                        let matched = scrubSupportReportText(String(cand[r]).trimmingCharacters(in: .whitespacesAndNewlines))
                        if !matched.isEmpty {
                            if !driveSet.contains(matched) && driveLetterPaths.count < 64 {
                                driveSet.insert(matched)
                                driveLetterPaths.append(matched)
                            }
                            addNotable(matched)
                            let slashNormalized = matched.replacingOccurrences(of: "\\", with: "/")
                            if slashNormalized != matched {
                                if !driveSet.contains(slashNormalized) && driveLetterPaths.count < 64 {
                                    driveSet.insert(slashNormalized)
                                    driveLetterPaths.append(slashNormalized)
                                }
                                addNotable(slashNormalized)
                            }
                        }
                    }
                }
            }
            if let matches = fileRegex?.matches(in: cand, options: [], range: nsRange) {
                for m in matches {
                    if let r = Range(m.range, in: cand) {
                        let matched = scrubSupportReportText(String(cand[r]).trimmingCharacters(in: .whitespacesAndNewlines))
                        if !matched.isEmpty {
                            if !fileSet.contains(matched) && referencedFiles.count < 64 {
                                fileSet.insert(matched)
                                referencedFiles.append(matched)
                            }
                            addNotable(matched)
                        }
                    }
                }
            }
            if let matches = regRegex?.matches(in: cand, options: [], range: nsRange) {
                for m in matches {
                    if let r = Range(m.range, in: cand) {
                        let matched = scrubSupportReportText(String(cand[r]).trimmingCharacters(in: .whitespacesAndNewlines))
                        if !matched.isEmpty {
                            if !regSet.contains(matched) && registryKeys.count < 64 {
                                regSet.insert(matched)
                                registryKeys.append(matched)
                            }
                            addNotable(matched)
                        }
                    }
                }
            }
        }

        return (notableStrings, driveLetterPaths, referencedFiles, registryKeys, hasKoreanCP949)
    }

    func resolveCandidatePrefixDirectories(instanceURL: URL?, instanceObj: [String: Any]?) -> [URL] {
        let fm = FileManager.default
        var existingURLs: [URL] = []
        var fallbackURLs: [URL] = []
        var seen: Set<String> = []
        func appendCandidate(_ path: String) {
            let std = URL(fileURLWithPath: path, isDirectory: true).standardizedFileURL
            if !seen.contains(std.path) {
                seen.insert(std.path)
                var isDir: ObjCBool = false
                if fm.fileExists(atPath: std.path, isDirectory: &isDir), isDir.boolValue {
                    existingURLs.append(std)
                } else {
                    fallbackURLs.append(std)
                }
            }
        }
        if let instanceURL {
            appendCandidate(Self.hostMetalPrefixPath(instanceURL: instanceURL, instance: instanceObj))
            let dataRoot = URL(fileURLWithPath: config.context.dataDirectory, isDirectory: true)
            let instName = instanceURL.lastPathComponent
            let slug = instName.components(separatedBy: ".").first ?? instName
            if !slug.isEmpty {
                appendCandidate(dataRoot.appendingPathComponent("store-prefixes/\(slug)", isDirectory: true).path)
            }
            appendCandidate(instanceURL.appendingPathComponent("shared/prefix", isDirectory: true).path)
        }
        return existingURLs + fallbackURLs
    }

    public static let publisherBlockedWineProtonCode = "publisher_blocked_wine_proton"
    public static let publisherBlockedWineProtonMessage =
        "The publisher of this game does not allow it to run on Windows compatibility software (error code E111000B)."

    public static func isPublisherBlockedWineProtonText(_ text: String) -> Bool {
        let lower = text.lowercased()
        return lower.contains("e111000b")
            || lower.contains("wine, proton, and steam deck are not supported")
            || lower.contains("wine, proton and steam deck are not supported")
            || lower.contains("not supported by this application") && lower.contains("proton")
    }

    public static func filterMeaningfulRuntimeLogLines(
        rawLog: String,
        maxLines: Int = 60
    ) -> (filteredTail: String, priorityDiagnostics: [String]) {
        var filteredLines: [String] = []
        var priorityDiagnostics: [String] = []
        var prioritySeen: Set<String> = []
        var inMvkDumpBlock = false
        var detectedPublisherBlock = false

        let priorityPatterns = [
            "exevery_metal_runtime_ready",
            "exevery_wine_ready",
            "msync",
            "cnc-ddraw",
            "ddraw",
            "winedlloverrides",
            "err:",
            "fixme:",
            "seh:",
            "unhandled exception",
            "c0000135",
            "e111000b",
            "wine, proton, and steam deck are not supported",
            "publisher_blocked_wine_proton",
            "failed to open",
            "could not load",
            "import_dll"
        ]

        for rawLine in rawLog.components(separatedBy: .newlines) {
            let trimmedRight = rawLine
                .replacingOccurrences(of: "\0", with: "")
                .replacingOccurrences(of: "\r", with: "")
            let trimmed = trimmedRight.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty {
                inMvkDumpBlock = false
                continue
            }
            let lower = trimmed.lowercased()
            if lower.contains("[mvk-info]") {
                inMvkDumpBlock = true
                continue
            }
            if inMvkDumpBlock {
                let startsIndented = trimmedRight.hasPrefix(" ") || trimmedRight.hasPrefix("\t")
                let looksLikeVulkanDump = trimmed.hasPrefix("VK_")
                    || lower.contains("vk_khr_")
                    || lower.contains("vk_ext_")
                    || lower.contains("vk_img_")
                    || lower.contains("vk_amd_")
                    || lower.contains("vk_nv_")
                    || lower.contains("vk_google_")
                    || lower.contains("vk_intel_")
                    || lower.contains("vk_valve_")
                    || lower.hasPrefix("gpu ")
                    || lower.hasPrefix("mtldevice")
                    || lower.hasPrefix("metal ")
                if startsIndented || looksLikeVulkanDump {
                    continue
                }
                inMvkDumpBlock = false
            }

            filteredLines.append(trimmed)
            if isPublisherBlockedWineProtonText(trimmed) {
                detectedPublisherBlock = true
            }
            if priorityPatterns.contains(where: { lower.contains($0) }) || isPublisherBlockedWineProtonText(trimmed) {
                if !prioritySeen.contains(trimmed) && priorityDiagnostics.count < 64 {
                    prioritySeen.insert(trimmed)
                    priorityDiagnostics.append(trimmed)
                }
            }
        }

        if detectedPublisherBlock {
            let diagEntry = "\(publisherBlockedWineProtonCode): \(publisherBlockedWineProtonMessage)"
            if !prioritySeen.contains(diagEntry) {
                priorityDiagnostics.insert(diagEntry, at: 0)
            }
        }

        let tailSlice = filteredLines.count > maxLines ? Array(filteredLines.suffix(maxLines)) : filteredLines
        return (tailSlice.joined(separator: "\n"), priorityDiagnostics)
    }

    public static func computeRecommendedRenderer(
        primaryPE: [String: Any],
        executables: [[String: Any]],
        vnEngineInfo: [String: Any],
        configuredRenderer: String
    ) -> (recommendedRenderer: String, reason: String, mismatchWarning: String?) {
        var importedLower: Set<String> = Set(((primaryPE["importedDlls"] as? [String]) ?? []).map { $0.lowercased() })
        if importedLower.isEmpty {
            for exe in executables {
                for dll in (exe["importedDlls"] as? [String]) ?? [] {
                    importedLower.insert(dll.lowercased())
                }
            }
        }

        let hasD3D10Plus = importedLower.contains(where: {
            ["d3d10.dll", "d3d10_1.dll", "d3d11.dll", "d3d12.dll", "dxgi.dll"].contains($0)
        })
        let hasD3D8Or9 = importedLower.contains(where: {
            ["d3d8.dll", "d3d9.dll"].contains($0)
        })
        let hasDdraw = importedLower.contains("ddraw.dll")
        let vnEngine = vnEngineInfo["engine"] as? String

        let recommended: String
        let reason: String
        if hasD3D10Plus {
            recommended = "dxmt"
            reason = "PE imports Direct3D 10/11/12 or DXGI DLLs; DXMT Metal translation is optimal."
        } else if hasD3D8Or9 {
            recommended = "auto"
            reason = "PE imports Direct3D 8/9 (d3d8.dll/d3d9.dll) without D3D10+; automatic draws Direct3D 9 with mtld3d on Metal."
        } else if hasDdraw {
            recommended = "cnc-ddraw"
            reason = "PE imports DirectDraw (ddraw.dll) without modern D3D; cnc-ddraw (WINEDLLOVERRIDES=ddraw=n,b) is strongly recommended."
        } else if let vnEngine, !vnEngine.isEmpty {
            recommended = "gdi"
            reason = "Detected visual novel engine (\(vnEngine)) using 2D GDI/software blitting."
        } else if importedLower.contains("gdi32.dll") && !importedLower.contains("opengl32.dll") && !importedLower.contains("vulkan-1.dll") {
            recommended = "gdi"
            reason = "PE imports GDI32/USER32 without DirectDraw or Direct3D."
        } else {
            recommended = "auto"
            reason = "No renderer-specific import found; automatic picks the renderer."
        }

        let cfgRaw = configuredRenderer.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        // exevery-core runs a stored d9vk as wined3d; compare what actually runs.
        let cfgLower = cfgRaw == "d9vk" ? "wined3d" : cfgRaw
        var mismatchWarning: String? = nil
        // Automatic already runs DXMT for Direct3D 10 and later.
        let automaticIsRight = cfgLower == "auto" && recommended == "dxmt"
        if !cfgLower.isEmpty, !automaticIsRight, cfgLower != recommended.lowercased() {
            if recommended == "cnc-ddraw" && (cfgLower == "dxmt" || cfgLower == "dxvk") {
                mismatchWarning = "Configured renderer '\(configuredRenderer)' targets D3D9–12, whereas this binary imports DirectDraw (ddraw.dll). Set renderer='cnc-ddraw' so DirectDraw calls are routed through cnc-ddraw."
            } else {
                mismatchWarning = "Configured renderer '\(configuredRenderer)' differs from PE-recommended renderer '\(recommended)' (\(reason))"
            }
        }
        return (recommended, reason, mismatchWarning)
    }

}
