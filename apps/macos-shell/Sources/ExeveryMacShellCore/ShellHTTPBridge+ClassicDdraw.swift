import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    public static func inspectDdrawIniSummary(
        at iniURL: URL,
        targetExeStem: String? = nil
    ) -> [String: Any] {
        let fm = FileManager.default
        let bakURL = URL(fileURLWithPath: iniURL.path + ".exevery.bak")
        let userBakURL = URL(fileURLWithPath: iniURL.path + ".user.bak")
        let exists = fm.fileExists(atPath: iniURL.path)
        let hasBackup = fm.fileExists(atPath: bakURL.path) || fm.fileExists(atPath: userBakURL.path)
        guard exists,
              let content = (try? String(contentsOf: iniURL, encoding: .utf8)) ?? (try? String(contentsOf: iniURL, encoding: .isoLatin1))
        else {
            return [
                "exists": false,
                "hasBackup": hasBackup,
                "sections": [:] as [String: [String: String]],
                "duplicateKeysDetected": [] as [String]
            ]
        }

        var sections: [String: [String: String]] = [:]
        var duplicateKeys: [String] = []
        var currentSection = "global"
        var seenPerSection: [String: Set<String>] = [:]

        for rawLine in content.components(separatedBy: .newlines) {
            let trimmed = rawLine.trimmingCharacters(in: .whitespacesAndNewlines)
            if trimmed.isEmpty || trimmed.hasPrefix(";") || trimmed.hasPrefix("#") {
                continue
            }
            if trimmed.hasPrefix("[") && trimmed.hasSuffix("]") && trimmed.count >= 2 {
                currentSection = String(trimmed.dropFirst().dropLast()).trimmingCharacters(in: .whitespacesAndNewlines)
                continue
            }
            if let eqRange = trimmed.range(of: "=") {
                let k = String(trimmed[..<eqRange.lowerBound]).trimmingCharacters(in: .whitespacesAndNewlines)
                let v = String(trimmed[eqRange.upperBound...]).trimmingCharacters(in: .whitespacesAndNewlines)
                guard !k.isEmpty else { continue }
                let secLower = currentSection.lowercased()
                let kLower = k.lowercased()
                if seenPerSection[secLower, default: []].contains(kLower) {
                    let dupDesc = "[\(currentSection)].\(k)"
                    if !duplicateKeys.contains(dupDesc) {
                        duplicateKeys.append(dupDesc)
                    }
                }
                seenPerSection[secLower, default: []].insert(kLower)
                var secMap = sections[currentSection] ?? [:]
                secMap[k] = v
                sections[currentSection] = secMap
            }
        }

        var trackedSections: [String: [String: String]] = [:]
        for (secName, kv) in sections {
            let lower = secName.lowercased()
            if lower == "ddraw" || (targetExeStem != nil && lower == targetExeStem!.lowercased()) || trackedSections.count < 6 {
                trackedSections[secName] = kv
            }
        }

        return [
            "exists": true,
            "hasBackup": hasBackup,
            "backupPath": fm.fileExists(atPath: bakURL.path) ? Self.scrubSupportReportText(bakURL.path) : (fm.fileExists(atPath: userBakURL.path) ? Self.scrubSupportReportText(userBakURL.path) : ""),
            "sections": trackedSections,
            "duplicateKeysDetected": duplicateKeys
        ]
    }

}
