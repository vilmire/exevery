import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    public static func replaceFontSmoothingInRegContent(
        _ content: String,
        ensureDesktopSection: Bool
    ) -> (String, Bool) {
        var changed = false
        var outLines: [String] = []
        var inDesktopSection = false
        var foundDesktopSection = false
        var hasSmoothing = false
        var hasSmoothingType = false
        var hasSmoothingGamma = false
        var hasSmoothingOrientation = false
        var hasDesktopLogPixels = false

        func flushDesktopMissingKeys(_ lines: inout [String], changedFlag: inout Bool) {
            if !hasSmoothing {
                lines.append("\"FontSmoothing\"=\"2\"")
                changedFlag = true
            }
            if !hasSmoothingGamma {
                lines.append("\"FontSmoothingGamma\"=dword:00000578")
                changedFlag = true
            }
            if !hasSmoothingOrientation {
                lines.append("\"FontSmoothingOrientation\"=dword:00000001")
                changedFlag = true
            }
            if !hasSmoothingType {
                lines.append("\"FontSmoothingType\"=dword:00000002")
                changedFlag = true
            }
            if !hasDesktopLogPixels {
                lines.append("\"LogPixels\"=dword:000000c0")
                changedFlag = true
            }
        }

        let lines = content.components(separatedBy: "\n")
        for rawLine in lines {
            let trimmed = rawLine.trimmingCharacters(in: CharacterSet(charactersIn: "\r \t"))
            let hasCR = rawLine.hasSuffix("\r")
            let suffix = hasCR ? "\r" : ""

            if trimmed.hasPrefix("[") {
                if inDesktopSection {
                    var insertIdx = outLines.count
                    while insertIdx > 0 && outLines[insertIdx - 1].trimmingCharacters(in: CharacterSet(charactersIn: "\r \t")).isEmpty {
                        insertIdx -= 1
                    }
                    var missingLines: [String] = []
                    flushDesktopMissingKeys(&missingLines, changedFlag: &changed)
                    for m in missingLines {
                        outLines.insert(m + suffix, at: insertIdx)
                        insertIdx += 1
                    }
                    inDesktopSection = false
                }
                let lowerHeader = trimmed.lowercased()
                if lowerHeader.hasPrefix("[control panel\\\\desktop]")
                    || lowerHeader.hasPrefix("[control panel\\desktop]") {
                    inDesktopSection = true
                    foundDesktopSection = true
                }
                outLines.append(rawLine)
                continue
            }

            let lowerTrimmed = trimmed.lowercased()
            if lowerTrimmed.hasPrefix("\"fontsmoothing\"=") {
                if inDesktopSection { hasSmoothing = true }
                if trimmed != "\"FontSmoothing\"=\"2\"" {
                    outLines.append("\"FontSmoothing\"=\"2\"" + suffix)
                    changed = true
                } else {
                    outLines.append(rawLine)
                }
                continue
            }
            if lowerTrimmed.hasPrefix("\"fontsmoothingtype\"=") {
                if inDesktopSection { hasSmoothingType = true }
                if trimmed != "\"FontSmoothingType\"=dword:00000002" {
                    outLines.append("\"FontSmoothingType\"=dword:00000002" + suffix)
                    changed = true
                } else {
                    outLines.append(rawLine)
                }
                continue
            }
            if lowerTrimmed.hasPrefix("\"fontsmoothinggamma\"=") {
                if inDesktopSection { hasSmoothingGamma = true }
                if lowerTrimmed == "\"fontsmoothinggamma\"=dword:00000000" {
                    outLines.append("\"FontSmoothingGamma\"=dword:00000578" + suffix)
                    changed = true
                } else {
                    outLines.append(rawLine)
                }
                continue
            }
            if lowerTrimmed.hasPrefix("\"fontsmoothingorientation\"=") {
                if inDesktopSection { hasSmoothingOrientation = true }
                if lowerTrimmed == "\"fontsmoothingorientation\"=dword:00000000" {
                    outLines.append("\"FontSmoothingOrientation\"=dword:00000001" + suffix)
                    changed = true
                } else {
                    outLines.append(rawLine)
                }
                continue
            }
            if lowerTrimmed.hasPrefix("\"logpixels\"=") {
                if inDesktopSection { hasDesktopLogPixels = true }
                if lowerTrimmed != "\"logpixels\"=dword:000000c0" {
                    outLines.append("\"LogPixels\"=dword:000000c0" + suffix)
                    changed = true
                } else {
                    outLines.append(rawLine)
                }
                continue
            }
            if lowerTrimmed.hasPrefix("\"retinamode\"=") {
                if trimmed != "\"RetinaMode\"=\"y\"" {
                    outLines.append("\"RetinaMode\"=\"y\"" + suffix)
                    changed = true
                } else {
                    outLines.append(rawLine)
                }
                continue
            }
            if lowerTrimmed.hasPrefix("\"disableembeddedbitmaps\"=") {
                if trimmed != "\"DisableEmbeddedBitmaps\"=\"Y\"" {
                    outLines.append("\"DisableEmbeddedBitmaps\"=\"Y\"" + suffix)
                    changed = true
                } else {
                    outLines.append(rawLine)
                }
                continue
            }

            let patchedLine = rawLine
                .replacingOccurrences(
                    of: "00,00,00,00,00,00,00,00,54,00,61,00,68,00,6f,00,6d,00,61,00",
                    with: "00,00,00,01,00,00,05,00,54,00,61,00,68,00,6f,00,6d,00,61,00"
                )
                .replacingOccurrences(
                    of: "00,00,00,01,00,00,00,00,54,00,61,00,68,00,6f,00,6d,00,61,00",
                    with: "00,00,00,01,00,00,05,00,54,00,61,00,68,00,6f,00,6d,00,61,00"
                )
                .replacingOccurrences(of: "\"MS Shell Dlg\"=\"NanumGothic\"", with: "\"MS Shell Dlg\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"MS Shell Dlg 2\"=\"NanumGothic\"", with: "\"MS Shell Dlg 2\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"Tahoma\"=\"NanumGothic\"", with: "\"Tahoma\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"Segoe UI\"=\"NanumGothic\"", with: "\"Segoe UI\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"Microsoft Sans Serif\"=\"NanumGothic\"", with: "\"Microsoft Sans Serif\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"MS Sans Serif\"=\"NanumGothic\"", with: "\"MS Sans Serif\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"Arial\"=\"NanumGothic\"", with: "\"Arial\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"System\"=\"NanumGothic\"", with: "\"System\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"Malgun Gothic\"=\"NanumGothic\"", with: "\"Malgun Gothic\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"Gulim\"=\"NanumGothic\"", with: "\"Gulim\"=\"Gulim\"")
                .replacingOccurrences(of: "\"GulimChe\"=\"NanumGothic\"", with: "\"GulimChe\"=\"GulimChe\"")
                .replacingOccurrences(of: "\"Dotum\"=\"NanumGothic\"", with: "\"Dotum\"=\"Dotum\"")
                .replacingOccurrences(of: "\"DotumChe\"=\"NanumGothic\"", with: "\"DotumChe\"=\"DotumChe\"")
                .replacingOccurrences(of: "\"Batang\"=\"NanumGothic\"", with: "\"Batang\"=\"Batang\"")
                .replacingOccurrences(of: "\"BatangChe\"=\"NanumGothic\"", with: "\"BatangChe\"=\"Batang\"")
                .replacingOccurrences(of: "\"맑은 고딕\"=\"NanumGothic\"", with: "\"맑은 고딕\"=\"Malgun Gothic\"")
                .replacingOccurrences(of: "\"굴림\"=\"NanumGothic\"", with: "\"굴림\"=\"Gulim\"")
                .replacingOccurrences(of: "\"굴림체\"=\"NanumGothic\"", with: "\"굴림체\"=\"GulimChe\"")
                .replacingOccurrences(of: "\"돋움\"=\"NanumGothic\"", with: "\"돋움\"=\"Dotum\"")
                .replacingOccurrences(of: "\"돋움체\"=\"NanumGothic\"", with: "\"돋움체\"=\"DotumChe\"")
                .replacingOccurrences(of: "\"바탕\"=\"NanumGothic\"", with: "\"바탕\"=\"Batang\"")
                .replacingOccurrences(of: "\"바탕체\"=\"NanumGothic\"", with: "\"바탕체\"=\"Batang\"")
                .replacingOccurrences(of: "\"Gungsuh\"=\"NanumGothic\"", with: "\"Gungsuh\"=\"Batang\"")
                .replacingOccurrences(of: "\"GungsuhChe\"=\"NanumGothic\"", with: "\"GungsuhChe\"=\"Batang\"")
                .replacingOccurrences(of: "\"\\xad74\\xb9bc\"=\"NanumGothic\"", with: "\"\\xad74\\xb9bc\"=\"Gulim\"")
                .replacingOccurrences(of: "\"\\xad74\\xb9bc\\xccb4\"=\"NanumGothic\"", with: "\"\\xad74\\xb9bc\\xccb4\"=\"GulimChe\"")
                .replacingOccurrences(of: "\"\\xb3cb\\xc6c0\"=\"NanumGothic\"", with: "\"\\xb3cb\\xc6c0\"=\"Dotum\"")
                .replacingOccurrences(of: "\"\\xb3cb\\xc6c0\\xccb4\"=\"NanumGothic\"", with: "\"\\xb3cb\\xc6c0\\xccb4\"=\"DotumChe\"")
                .replacingOccurrences(of: "\"\\xbc14\\xd0d5\"=\"NanumGothic\"", with: "\"\\xbc14\\xd0d5\"=\"Batang\"")
                .replacingOccurrences(of: "\"\\xbc14\\xd0d5\\xccb4\"=\"NanumGothic\"", with: "\"\\xbc14\\xd0d5\\xccb4\"=\"Batang\"")
                .replacingOccurrences(of: "\"\\xad81\\xc11c\"=\"NanumGothic\"", with: "\"\\xad81\\xc11c\"=\"Batang\"")
                .replacingOccurrences(of: "\"\\xad81\\xc11c\\xccb4\"=\"NanumGothic\"", with: "\"\\xad81\\xc11c\\xccb4\"=\"Batang\"")
                .replacingOccurrences(of: "=\"NanumGothic\"", with: "=\"Malgun Gothic\"")
            if patchedLine != rawLine {
                changed = true
            }
            outLines.append(patchedLine)
        }

        if inDesktopSection {
            var insertIdx = outLines.count
            while insertIdx > 0 && outLines[insertIdx - 1].trimmingCharacters(in: CharacterSet(charactersIn: "\r \t")).isEmpty {
                insertIdx -= 1
            }
            var missingLines: [String] = []
            flushDesktopMissingKeys(&missingLines, changedFlag: &changed)
            for m in missingLines {
                outLines.insert(m, at: insertIdx)
                insertIdx += 1
            }
        }

        var result = outLines.joined(separator: "\n")
        if ensureDesktopSection && !foundDesktopSection {
            if !result.hasSuffix("\n") { result.append("\n") }
            result.append("""

[Control Panel\\\\Desktop] 1760000000
"FontSmoothing"="2"
"FontSmoothingGamma"=dword:00000578
"FontSmoothingOrientation"=dword:00000001
"FontSmoothingType"=dword:00000002
"LogPixels"=dword:000000c0

""")
            changed = true
        }
        return (result, changed)
    }

    public static func ensureWindowsNtCurrentVersionMetadataInSystemReg(prefixURL: URL) {
        prefixRegistryMutationLock.lock()
        defer { prefixRegistryMutationLock.unlock() }
        let sysRegURL = prefixURL.appendingPathComponent("system.reg")
        var sysReg = (try? String(contentsOf: sysRegURL, encoding: .utf8))
            ?? "WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n"
        var changed = false

        let requiredKeys: [(String, String)] = [
            ("CurrentBuild", "\"CurrentBuild\"=\"19045\""),
            ("CurrentBuildNumber", "\"CurrentBuildNumber\"=\"19045\""),
            ("EditionID", "\"EditionID\"=\"Professional\""),
            ("ProductName", "\"ProductName\"=\"Windows 10 Pro\"")
        ]
        let sections = [
            "[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion]",
            "[Software\\\\Wow6432Node\\\\Microsoft\\\\Windows NT\\\\CurrentVersion]"
        ]

        for sectionHeader in sections {
            if let range = sysReg.range(of: sectionHeader, options: .caseInsensitive) {
                let afterHeader = sysReg[range.upperBound...]
                let nextSectionRange = afterHeader.range(of: "\n[")
                let sectionEnd = nextSectionRange?.lowerBound ?? sysReg.endIndex
                let sectionBody = String(sysReg[range.upperBound..<sectionEnd])
                let sectionLower = sectionBody.lowercased()
                var missingLines: [String] = []
                for (keyName, fullLine) in requiredKeys {
                    if !sectionLower.contains("\"\(keyName.lowercased())\"=") {
                        missingLines.append(fullLine)
                    }
                }
                if !missingLines.isEmpty {
                    let insertPoint: String.Index
                    if let firstNewline = sysReg[range.upperBound..<sectionEnd].firstIndex(of: "\n") {
                        insertPoint = sysReg.index(after: firstNewline)
                    } else {
                        sysReg.insert("\n", at: sectionEnd)
                        insertPoint = sysReg.index(after: sectionEnd)
                    }
                    let insertion = missingLines.joined(separator: "\n") + "\n"
                    sysReg.insert(contentsOf: insertion, at: insertPoint)
                    changed = true
                }
            } else {
                if !sysReg.hasSuffix("\n") { sysReg.append("\n") }
                sysReg.append("\n\(sectionHeader) 1760000000\n")
                for (_, fullLine) in requiredKeys {
                    sysReg.append("\(fullLine)\n")
                }
                changed = true
            }
        }

        if changed {
            try? sysReg.write(to: sysRegURL, atomically: true, encoding: .utf8)
        }
    }

    public static func ensureClearTypeFontSmoothingInPrefixRegs(prefixURL: URL) {
        prefixRegistryMutationLock.lock()
        defer { prefixRegistryMutationLock.unlock() }
        let fm = FileManager.default
        try? fm.createDirectory(at: prefixURL, withIntermediateDirectories: true)

        let userRegURL = prefixURL.appendingPathComponent("user.reg")
        var userReg = (try? String(contentsOf: userRegURL, encoding: .utf8))
            ?? "WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\S-1-5-21-0-0-0-1000\n\n"
        var (updatedUserReg, userChanged) = replaceFontSmoothingInRegContent(userReg, ensureDesktopSection: true)
        userReg = updatedUserReg

        if !userReg.contains("[Software\\\\Wine\\\\Mac Driver]") {
            if !userReg.hasSuffix("\n") { userReg.append("\n") }
            userReg.append("""

[Software\\\\Wine\\\\Mac Driver] 1760000000
"RetinaMode"="y"

""")
            userChanged = true
        } else if !userReg.contains("\"RetinaMode\"=\"y\"") {
            if let r = userReg.range(of: "[Software\\\\Wine\\\\Mac Driver]"),
               let nl = userReg[r.lowerBound...].firstIndex(of: "\n") {
                userReg.insert(contentsOf: "\n\"RetinaMode\"=\"y\"", at: nl)
                userChanged = true
            }
        }
        if !userReg.contains("[Software\\\\Fonts]") {
            if !userReg.hasSuffix("\n") { userReg.append("\n") }
            userReg.append("""

[Software\\\\Fonts] 1760000000
"LogPixels"=dword:000000c0

""")
            userChanged = true
        }
        if !userReg.contains("[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI]") {
            if !userReg.hasSuffix("\n") { userReg.append("\n") }
            userReg.append("""

[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI] 1760000000
"LogPixels"=dword:000000c0

""")
            userChanged = true
        }

        if !userReg.contains("[Software\\\\Wine\\\\Fonts\\\\Replacements]") {
            if !userReg.hasSuffix("\n") { userReg.append("\n") }
            userReg.append("""

[Software\\\\Wine\\\\Fonts\\\\Replacements] 1760000000
"Arial"="Malgun Gothic"
"Batang"="Batang"
"BatangChe"="Batang"
"Dotum"="Dotum"
"DotumChe"="DotumChe"
"Fixedsys"="GulimChe"
"Gulim"="Gulim"
"GulimChe"="GulimChe"
"Gungsuh"="Batang"
"Malgun Gothic"="Malgun Gothic"
"Microsoft Sans Serif"="Malgun Gothic"
"MS Gothic"="Gulim"
"MS PGothic"="Gulim"
"MS Sans Serif"="Malgun Gothic"
"MS Shell Dlg"="Malgun Gothic"
"MS Shell Dlg 2"="Malgun Gothic"
"MS UI Gothic"="Malgun Gothic"
"Segoe UI"="Malgun Gothic"
"System"="Malgun Gothic"
"Tahoma"="Malgun Gothic"
"바탕"="Batang"
"돋움"="Dotum"
"돋움체"="DotumChe"
"굴림"="Gulim"
"굴림체"="GulimChe"
"맑은 고딕"="Malgun Gothic"

""")
            userChanged = true
        }
        if !userReg.contains("\"DisableEmbeddedBitmaps\"=\"Y\"") {
            if !userReg.hasSuffix("\n") { userReg.append("\n") }
            userReg.append("""

[Software\\\\Wine\\\\Fonts] 1760000000
"DisableEmbeddedBitmaps"="Y"
"LogPixels"=dword:000000c0

""")
            userChanged = true
        }
        if userChanged || !fm.fileExists(atPath: userRegURL.path) {
            try? userReg.write(to: userRegURL, atomically: true, encoding: .utf8)
        }

        let sysRegURL = prefixURL.appendingPathComponent("system.reg")
        let rawSysReg = (try? String(contentsOf: sysRegURL, encoding: .utf8))
            ?? "WINE REGISTRY Version 2\n;; All keys relative to \\\\Machine\n\n"
        var (updatedSysReg, sysChanged) = replaceFontSmoothingInRegContent(rawSysReg, ensureDesktopSection: true)
        if !updatedSysReg.contains("[Software\\\\Wine\\\\Mac Driver]") {
            if !updatedSysReg.hasSuffix("\n") { updatedSysReg.append("\n") }
            updatedSysReg.append("""

[Software\\\\Wine\\\\Mac Driver] 1760000000
"RetinaMode"="y"

""")
            sysChanged = true
        }
        if !updatedSysReg.contains("[Software\\\\Fonts]") {
            if !updatedSysReg.hasSuffix("\n") { updatedSysReg.append("\n") }
            updatedSysReg.append("""

[Software\\\\Fonts] 1760000000
"LogPixels"=dword:000000c0

""")
            sysChanged = true
        }
        if !updatedSysReg.contains("[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI]") {
            if !updatedSysReg.hasSuffix("\n") { updatedSysReg.append("\n") }
            updatedSysReg.append("""

[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI] 1760000000
"LogPixels"=dword:000000c0

""")
            sysChanged = true
        }
        if !updatedSysReg.contains("[System\\\\CurrentControlSet\\\\Hardware Profiles\\\\Current\\\\Software\\\\Fonts]") {
            if !updatedSysReg.hasSuffix("\n") { updatedSysReg.append("\n") }
            updatedSysReg.append("""

[System\\\\CurrentControlSet\\\\Hardware Profiles\\\\Current\\\\Software\\\\Fonts] 1760000000
"LogPixels"=dword:000000c0

""")
            sysChanged = true
        }
        let multiCjkChain = "malgun.ttf,Malgun Gothic\\0gulim.ttf,Gulim\\0meiryo.ttf,Meiryo\\0msgothic.ttf,MS Gothic\\0msyh.ttf,Microsoft YaHei\\0msjh.ttf,Microsoft JhengHei\\0simsun.ttf,SimSun\\0AppleSDGothicNeo.ttc,Apple SD Gothic Neo\\0"
        if !updatedSysReg.contains("# Exevery CJK FontSubstitutes and FontLink v6") {
            if !updatedSysReg.hasSuffix("\n") { updatedSysReg.append("\n") }
            updatedSysReg.append("""

# Exevery CJK FontSubstitutes and FontLink v6
[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontSubstitutes] 1700000000
"MS Shell Dlg"="Malgun Gothic"
"MS Shell Dlg 2"="Malgun Gothic"
"Tahoma"="Malgun Gothic"
"Segoe UI"="Malgun Gothic"
"Microsoft Sans Serif"="Malgun Gothic"
"MS Sans Serif"="Malgun Gothic"
"Arial"="Malgun Gothic"
"System"="Malgun Gothic"
"Fixedsys"="GulimChe"
"Malgun Gothic"="Malgun Gothic"
"맑은 고딕"="맑은 고딕"
"Gulim"="Gulim"
"굴림"="굴림"
"GulimChe"="GulimChe"
"굴림체"="굴림체"
"Dotum"="Dotum"
"돋움"="돋움"
"DotumChe"="DotumChe"
"돋움체"="돋움체"
"Batang"="Batang"
"바탕"="바탕"
"MS Gothic"="MS Gothic"
"MS PGothic"="MS PGothic"
"MS UI Gothic"="MS UI Gothic"
"Meiryo"="Meiryo"
"Meiryo UI"="Meiryo"
"Yu Gothic"="Yu Gothic"
"Yu Gothic UI"="Yu Gothic"
"ＭＳ ゴシック"="MS Gothic"
"ＭＳ Ｐゴシック"="MS PGothic"
"メイリオ"="Meiryo"
"游ゴシック"="Yu Gothic"
"Microsoft YaHei"="Microsoft YaHei"
"Microsoft YaHei UI"="Microsoft YaHei"
"微软雅黑"="Microsoft YaHei"
"SimSun"="SimSun"
"NSimSun"="NSimSun"
"SimHei"="SimHei"
"宋体"="SimSun"
"新宋体"="NSimSun"
"黑体"="SimHei"
"Microsoft JhengHei"="Microsoft JhengHei"
"Microsoft JhengHei UI"="Microsoft JhengHei"
"微軟正黑體"="Microsoft JhengHei"
"MingLiU"="MingLiU"
"PMingLiU"="PMingLiU"
"細明體"="MingLiU"
"新細明體"="PMingLiU"

[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\Fonts] 1700000000
"Malgun Gothic (TrueType)"="malgun.ttf"
"Malgun Gothic Bold (TrueType)"="malgunbd.ttf"
"맑은 고딕 (TrueType)"="malgun.ttf"
"Gulim (TrueType)"="gulim.ttf"
"굴림 (TrueType)"="gulim.ttf"
"GulimChe (TrueType)"="gulimche.ttf"
"굴림체 (TrueType)"="gulimche.ttf"
"Dotum (TrueType)"="dotum.ttf"
"돋움 (TrueType)"="dotum.ttf"
"DotumChe (TrueType)"="dotumche.ttf"
"돋움체 (TrueType)"="dotumche.ttf"
"Batang (TrueType)"="batang.ttf"
"바탕 (TrueType)"="batang.ttf"
"Meiryo (TrueType)"="meiryo.ttf"
"Meiryo Bold (TrueType)"="meiryob.ttf"
"メイリオ (TrueType)"="meiryo.ttf"
"MS Gothic (TrueType)"="msgothic.ttf"
"ＭＳ ゴシック (TrueType)"="msgothic.ttf"
"MS PGothic (TrueType)"="mspgothic.ttf"
"ＭＳ Ｐゴシック (TrueType)"="mspgothic.ttf"
"MS UI Gothic (TrueType)"="msuigothic.ttf"
"Yu Gothic (TrueType)"="yugothic.ttf"
"Yu Gothic Bold (TrueType)"="yugothb.ttf"
"游ゴシック (TrueType)"="yugothic.ttf"
"Microsoft YaHei (TrueType)"="msyh.ttf"
"Microsoft YaHei Bold (TrueType)"="msyhbd.ttf"
"微软雅黑 (TrueType)"="msyh.ttf"
"SimSun (TrueType)"="simsun.ttf"
"宋体 (TrueType)"="simsun.ttf"
"NSimSun (TrueType)"="nsimsun.ttf"
"新宋体 (TrueType)"="nsimsun.ttf"
"SimHei (TrueType)"="simhei.ttf"
"黑体 (TrueType)"="simhei.ttf"
"Microsoft JhengHei (TrueType)"="msjh.ttf"
"Microsoft JhengHei Bold (TrueType)"="msjhbd.ttf"
"微軟正黑體 (TrueType)"="msjh.ttf"
"MingLiU (TrueType)"="mingliu.ttf"
"細明體 (TrueType)"="mingliu.ttf"
"PMingLiU (TrueType)"="pmingliu.ttf"
"新細明體 (TrueType)"="pmingliu.ttf"
"Tahoma (TrueType)"="tahoma.ttf"
"Tahoma Bold (TrueType)"="tahomabd.ttf"
"Microsoft Sans Serif (TrueType)"="micross.ttf"
"Segoe UI (TrueType)"="segoeui.ttf"
"Segoe UI Bold (TrueType)"="segoeuib.ttf"
"Apple SD Gothic Neo (TrueType)"="AppleSDGothicNeo.ttc"

[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontLink\\\\SystemLink] 1700000000
"Tahoma"=str(7):"\(multiCjkChain)"
"MS Shell Dlg"=str(7):"\(multiCjkChain)"
"MS Shell Dlg 2"=str(7):"\(multiCjkChain)"
"Microsoft Sans Serif"=str(7):"\(multiCjkChain)"
"MS Sans Serif"=str(7):"\(multiCjkChain)"
"Lucida Grande"=str(7):"\(multiCjkChain)"
"Lucida Sans Unicode"=str(7):"\(multiCjkChain)"
"Arial"=str(7):"\(multiCjkChain)"
"Segoe UI"=str(7):"\(multiCjkChain)"
"System"=str(7):"\(multiCjkChain)"
"Verdana"=str(7):"\(multiCjkChain)"
"Trebuchet MS"=str(7):"\(multiCjkChain)"
"Fixedsys"=str(7):"gulimche.ttf,GulimChe\\0msgothic.ttf,MS Gothic\\0\(multiCjkChain)"
"Consolas"=str(7):"gulimche.ttf,GulimChe\\0msgothic.ttf,MS Gothic\\0\(multiCjkChain)"
"Courier New"=str(7):"gulimche.ttf,GulimChe\\0msgothic.ttf,MS Gothic\\0\(multiCjkChain)"

""")
            sysChanged = true
        }
        if sysChanged || !fm.fileExists(atPath: sysRegURL.path) {
            try? updatedSysReg.write(to: sysRegURL, atomically: true, encoding: .utf8)
        }
        ensureWindowsNtCurrentVersionMetadataInSystemReg(prefixURL: prefixURL)

        let userdefRegURL = prefixURL.appendingPathComponent("userdef.reg")
        let rawUserdef = (try? String(contentsOf: userdefRegURL, encoding: .utf8))
            ?? "WINE REGISTRY Version 2\n;; All keys relative to \\\\User\\\\.Default\n\n"
        var (updatedUserdef, userdefChanged) = replaceFontSmoothingInRegContent(rawUserdef, ensureDesktopSection: true)
        if !updatedUserdef.contains("[Software\\\\Wine\\\\Mac Driver]") {
            if !updatedUserdef.hasSuffix("\n") { updatedUserdef.append("\n") }
            updatedUserdef.append("""

[Software\\\\Wine\\\\Mac Driver] 1760000000
"RetinaMode"="y"

[Software\\\\Fonts] 1760000000
"LogPixels"=dword:000000c0

[Software\\\\Microsoft\\\\Windows NT\\\\CurrentVersion\\\\FontDPI] 1760000000
"LogPixels"=dword:000000c0

""")
            userdefChanged = true
        }
        if userdefChanged || !fm.fileExists(atPath: userdefRegURL.path) {
            try? updatedUserdef.write(to: userdefRegURL, atomically: true, encoding: .utf8)
        }

        let compatRegURL = prefixURL.appendingPathComponent(".exevery-runtime-links/host-metal-compat.reg")
        if fm.fileExists(atPath: compatRegURL.path),
           let rawCompat = try? String(contentsOf: compatRegURL, encoding: .utf8) {
            let (updatedCompat, compatChanged) = replaceFontSmoothingInRegContent(rawCompat, ensureDesktopSection: false)
            if compatChanged {
                try? updatedCompat.write(to: compatRegURL, atomically: true, encoding: .utf8)
            }
        }
    }

    /// Puts the CJK and Windows UI fonts from the app's cache into the prefix, and brings the
    /// display and font smoothing values of its registry up to date. The runner makes the cache.
    public static func ensureCJKFonts(prefixURL: URL) {
        let fm = FileManager.default
        // This runs in the background: the app may have been removed, or its drive, meanwhile.
        // Neither may come back as a folder with nothing but fonts in it.
        let driveC = prefixURL.appendingPathComponent("drive_c", isDirectory: true)
        guard fm.fileExists(atPath: driveC.path) else { return }
        let cache = ShellRuntimePaths.appFolder("cache/korean-fonts-v6")
        let fontsDir = prefixURL.appendingPathComponent("drive_c/windows/Fonts", isDirectory: true)

        // Checked every time, also when the fonts are there already: the display and font
        // smoothing values in user.reg and system.reg.
        ensureClearTypeFontSmoothingInPrefixRegs(prefixURL: prefixURL)

        let fontFiles = [
            "malgun.ttf", "malgunbd.ttf", "gulim.ttf", "gulimche.ttf",
            "dotum.ttf", "dotumche.ttf", "batang.ttf",
            "meiryo.ttf", "meiryob.ttf", "msgothic.ttf", "mspgothic.ttf", "msuigothic.ttf",
            "yugothic.ttf", "yugothb.ttf",
            "msyh.ttf", "msyhbd.ttf", "simsun.ttf", "nsimsun.ttf", "simhei.ttf",
            "msjh.ttf", "msjhbd.ttf", "mingliu.ttf", "pmingliu.ttf",
            "tahoma.ttf", "tahomabd.ttf", "micross.ttf", "segoeui.ttf", "segoeuib.ttf"
        ]

        guard fm.fileExists(atPath: driveC.path) else { return }
        try? fm.createDirectory(at: fontsDir, withIntermediateDirectories: true)

        if fm.fileExists(atPath: cache.path) {
            for f in fontFiles {
                let src = cache.appendingPathComponent(f)
                let dst = fontsDir.appendingPathComponent(f)
                if fm.fileExists(atPath: src.path) {
                    let srcSize = (try? fm.attributesOfItem(atPath: src.path)[.size] as? UInt64) ?? 0
                    let dstSize = (try? fm.attributesOfItem(atPath: dst.path)[.size] as? UInt64) ?? 0
                    if !fm.fileExists(atPath: dst.path) || dstSize != srcSize {
                        _ = Self.cloneOrCopyFile(from: src.path, to: dst.path)
                    }
                }
            }
        }
        for folder in [fontsDir, prefixURL] {
            let marker = folder.appendingPathComponent(".exevery-cjk-fonts-v6-ready")
            try? "korean-fonts-v6\n".write(to: marker, atomically: true, encoding: .utf8)
        }
        // Runtime bundles are immutable; Korean fonts are staged only into
        // the instance prefix (`drive_c/windows/Fonts`).
    }
}
