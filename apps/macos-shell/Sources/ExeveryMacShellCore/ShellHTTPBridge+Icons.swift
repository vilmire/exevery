import Foundation
import CoreFoundation
import Darwin
import CryptoKit
#if canImport(AppKit)
import AppKit
import ImageIO
#endif

extension ShellHTTPBridge {
    #if canImport(AppKit)
    public static func renderMacAppBundleIcon(sourceExePath: String?, title: String) -> NSImage? {
        var extractedImage: NSImage? = nil
        if let exePath = sourceExePath,
           let iconDataURL = extractPEIconDataURL(fromExecutableAt: exePath),
           let commaIdx = iconDataURL.firstIndex(of: ",") {
            let b64 = String(iconDataURL[iconDataURL.index(after: commaIdx)...])
            if let pngData = Data(base64Encoded: b64) {
                extractedImage = NSImage(data: pngData)
            }
        }

        let canvasSize = NSSize(width: 512, height: 512)
        guard let rep = NSBitmapImageRep(
            bitmapDataPlanes: nil,
            pixelsWide: 512,
            pixelsHigh: 512,
            bitsPerSample: 8,
            samplesPerPixel: 4,
            hasAlpha: true,
            isPlanar: false,
            colorSpaceName: .deviceRGB,
            bytesPerRow: 0,
            bitsPerPixel: 0
        ) else {
            return extractedImage
        }

        NSGraphicsContext.saveGraphicsState()
        if let ctx = NSGraphicsContext(bitmapImageRep: rep) {
            NSGraphicsContext.current = ctx
            ctx.imageInterpolation = .high

            let squircleRect = NSRect(x: 32, y: 32, width: 448, height: 448)
            let squirclePath = NSBezierPath(roundedRect: squircleRect, xRadius: 100, yRadius: 100)

            let bgGradient = NSGradient(
                starting: NSColor(calibratedRed: 0.14, green: 0.16, blue: 0.22, alpha: 1.0),
                ending: NSColor(calibratedRed: 0.08, green: 0.09, blue: 0.13, alpha: 1.0)
            )
            bgGradient?.draw(in: squirclePath, angle: -90)

            NSColor(calibratedWhite: 1.0, alpha: 0.14).setStroke()
            squirclePath.lineWidth = 4
            squirclePath.stroke()

            if let inner = extractedImage {
                squirclePath.addClip()
                let iconRect = NSRect(x: 68, y: 68, width: 376, height: 376)
                inner.draw(
                    in: iconRect,
                    from: .zero,
                    operation: .sourceOver,
                    fraction: 1.0,
                    respectFlipped: true,
                    hints: [.interpolation: NSNumber(value: NSImageInterpolation.high.rawValue)]
                )
            } else {
                let trimmed = title.trimmingCharacters(in: .whitespacesAndNewlines)
                let monogram = String((trimmed.isEmpty ? "App" : trimmed).prefix(2)).uppercased()
                let paragraph = NSMutableParagraphStyle()
                paragraph.alignment = .center
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.systemFont(ofSize: 176, weight: .bold),
                    .foregroundColor: NSColor(calibratedWhite: 0.96, alpha: 1.0),
                    .paragraphStyle: paragraph
                ]
                let str = NSAttributedString(string: monogram, attributes: attrs)
                let textSize = str.size()
                let textRect = NSRect(
                    x: (512 - textSize.width) / 2.0,
                    y: (512 - textSize.height) / 2.0,
                    width: textSize.width,
                    height: textSize.height
                )
                str.draw(in: textRect)
            }
        }
        NSGraphicsContext.restoreGraphicsState()

        let finalImage = NSImage(size: canvasSize)
        finalImage.addRepresentation(rep)
        return finalImage
    }

    @discardableResult
    public static func writeICNSFile(from image: NSImage, to icnsURL: URL) -> Bool {
        guard let cgImage = image.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
            return false
        }
        if let dest = CGImageDestinationCreateWithURL(icnsURL as CFURL, "com.apple.icns" as CFString, 1, nil) {
            CGImageDestinationAddImage(dest, cgImage, nil)
            if CGImageDestinationFinalize(dest) {
                return true
            }
        }
        if let tiff = image.tiffRepresentation,
           let rep = NSBitmapImageRep(data: tiff),
           let png = rep.representation(using: .png, properties: [:]) {
            try? png.write(to: icnsURL, options: .atomic)
            return true
        }
        return false
    }
    #endif

    /// The program icon (`RT_GROUP_ICON` / `RT_ICON`) of a Windows executable as a
    /// `data:image/...;base64` URI.
    /// The program is looked at again, for an update, once `checkedEvery` seconds have passed.
    public static func extractPEIconDataURL(fromExecutableAt path: String, checkedEvery: TimeInterval = 60) -> String? {
        if let cached = cachedPEIcon(path, checkedEvery: checkedEvery) {
            return cached.isEmpty ? nil : cached
        }

        let source = PictureCache.state(ofFileAt: path)
        let result = parsePEIconDataURL(fromExecutableAt: path)
        // "No icon" is only an answer when the program itself could be read.
        var unreadable = false
        if result == nil {
            let handle = FileHandle(forReadingAtPath: path)
            unreadable = (try? handle?.read(upToCount: 2)) != Data([0x4D, 0x5A])
            try? handle?.close()
        }
        peIconCacheLock.lock()
        peIconCache[path] = result ?? ""
        peIconSources[path] = source
        peIconChecked[path] = Date()
        peIconRetryAfter[path] = unreadable ? Date().addingTimeInterval(10) : nil
        peIconCacheLock.unlock()
        return result
    }

    /// The remembered answer for a program ("" = it has no icon), or nil when it has to be read.
    static func cachedPEIcon(_ path: String, checkedEvery: TimeInterval = 60) -> String? {
        peIconCacheLock.lock()
        let cached = peIconCache[path]
        let retry = peIconRetryAfter[path]
        let source = peIconSources[path]
        let due = peIconChecked[path].map { Date().timeIntervalSince($0) >= checkedEvery } ?? true
        if due { peIconChecked[path] = Date() }
        peIconCacheLock.unlock()
        if let retry, retry <= Date() { return nil }
        // An update puts another program, often with another icon, in its place.
        // One that is not there now (its drive is away) keeps what it had.
        if cached != nil, due, let now = PictureCache.state(ofFileAt: path), now != source {
            peIconCacheLock.lock()
            peIconCache[path] = nil
            peMetadataCache[path] = nil
            peIconCacheLock.unlock()
            return nil
        }
        return cached
    }

    /// The size lists use (32–128 px), or with `largest` the biggest one there is.
    static func parsePEIconDataURL(fromExecutableAt path: String, largest: Bool = false) -> String? {
        guard let data = try? Data(contentsOf: URL(fileURLWithPath: path), options: .mappedIfSafe),
              data.count >= 0x80
        else { return nil }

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

        guard u16(0) == 0x5A4D,
              let peOff32 = u32(0x3C)
        else { return nil }
        let peOff = Int(peOff32)
        guard u32(peOff) == 0x00004550,
              let numSections = u16(peOff + 6),
              let optHeaderSize = u16(peOff + 20),
              let magic = u16(peOff + 24)
        else { return nil }

        let ddOff = peOff + 24 + (magic == 0x20B ? 112 : 96)
        guard let rsrcRVA = u32(ddOff + 16),
              let rsrcSize = u32(ddOff + 20),
              rsrcRVA > 0, rsrcSize > 0
        else { return nil }

        let secTableOff = peOff + 24 + Int(optHeaderSize)
        struct PESection {
            let vAddr: UInt32
            let span: UInt32
            let rawPtr: UInt32
        }
        var sections: [PESection] = []
        for i in 0..<Int(numSections) {
            let sOff = secTableOff + i * 40
            guard let vSize = u32(sOff + 8),
                  let vAddr = u32(sOff + 12),
                  let rawSize = u32(sOff + 16),
                  let rawPtr = u32(sOff + 20)
            else { break }
            sections.append(PESection(vAddr: vAddr, span: max(vSize, rawSize), rawPtr: rawPtr))
        }

        func rvaToOffset(_ rva: UInt32) -> Int? {
            for sec in sections {
                if rva >= sec.vAddr && rva < sec.vAddr &+ sec.span {
                    let off = Int(sec.rawPtr) + Int(rva - sec.vAddr)
                    return (off >= 0 && off < data.count) ? off : nil
                }
            }
            return nil
        }

        guard let rsrcBase = rvaToOffset(rsrcRVA) else { return nil }

        func dirEntries(at dirOff: Int) -> [(idOrName: UInt32, offsetToData: UInt32)] {
            guard let named = u16(dirOff + 12),
                  let idCount = u16(dirOff + 14)
            else { return [] }
            let total = min(Int(named) + Int(idCount), 256)
            var list: [(UInt32, UInt32)] = []
            for i in 0..<total {
                let eOff = dirOff + 16 + i * 8
                guard let idOrName = u32(eOff),
                      let offsetToData = u32(eOff + 4)
                else { break }
                list.append((idOrName, offsetToData))
            }
            return list
        }

        let rootEntries = dirEntries(at: rsrcBase)
        guard let iconTypeEntry = rootEntries.first(where: { $0.idOrName == 3 && ($0.offsetToData & 0x8000_0000) != 0 }),
              let grpTypeEntry = rootEntries.first(where: { $0.idOrName == 14 && ($0.offsetToData & 0x8000_0000) != 0 })
        else { return nil }

        // Map RT_ICON id -> (rva, size)
        var iconMap: [UInt16: (rva: UInt32, size: UInt32)] = [:]
        let iconDirOff = rsrcBase + Int(iconTypeEntry.offsetToData & 0x7FFF_FFFF)
        for iconNameEntry in dirEntries(at: iconDirOff) {
            guard (iconNameEntry.idOrName & 0x8000_0000) == 0,
                  (iconNameEntry.offsetToData & 0x8000_0000) != 0
            else { continue }
            let iconID = UInt16(truncatingIfNeeded: iconNameEntry.idOrName)
            let langDirOff = rsrcBase + Int(iconNameEntry.offsetToData & 0x7FFF_FFFF)
            guard let firstLang = dirEntries(at: langDirOff).first,
                  (firstLang.offsetToData & 0x8000_0000) == 0
            else { continue }
            let dataEntryOff = rsrcBase + Int(firstLang.offsetToData)
            if let dataRVA = u32(dataEntryOff), let dataSize = u32(dataEntryOff + 4), dataSize > 0 {
                iconMap[iconID] = (dataRVA, dataSize)
            }
        }
        guard !iconMap.isEmpty else { return nil }

        // Read first RT_GROUP_ICON -> first language leaf
        let grpDirOff = rsrcBase + Int(grpTypeEntry.offsetToData & 0x7FFF_FFFF)
        guard let firstGrp = dirEntries(at: grpDirOff).first(where: { ($0.offsetToData & 0x8000_0000) != 0 }) else {
            return nil
        }
        let grpLangDirOff = rsrcBase + Int(firstGrp.offsetToData & 0x7FFF_FFFF)
        guard let firstGrpLang = dirEntries(at: grpLangDirOff).first(where: { ($0.offsetToData & 0x8000_0000) == 0 }) else {
            return nil
        }
        let grpDataEntryOff = rsrcBase + Int(firstGrpLang.offsetToData)
        guard let grpRVA = u32(grpDataEntryOff),
              let grpSize = u32(grpDataEntryOff + 4),
              grpSize >= 6,
              let grpOff = rvaToOffset(grpRVA),
              u16(grpOff + 2) == 1,
              let count = u16(grpOff + 4), count > 0
        else { return nil }

        var bestScore = -1
        var bestEntryOffset = -1
        var bestIconID: UInt16 = 0
        for i in 0..<min(Int(count), 64) {
            let eOff = grpOff + 6 + i * 14
            guard eOff + 14 <= data.count,
                  let bitCount = u16(eOff + 6),
                  let nID = u16(eOff + 12),
                  iconMap[nID] != nil
            else { continue }
            let rawW = Int(data[eOff])
            let width = rawW == 0 ? 256 : rawW
            let sizeScore = (width >= 32 && width <= 128) ? (width * 10) : width
            let score = largest ? width * 100 + Int(bitCount) : Int(bitCount) * 1000 + sizeScore
            if score > bestScore {
                bestScore = score
                bestEntryOffset = eOff
                bestIconID = nID
            }
        }
        guard bestEntryOffset >= 0,
              let chosen = iconMap[bestIconID],
              let iconDataOff = rvaToOffset(chosen.rva),
              iconDataOff + Int(chosen.size) <= data.count
        else { return nil }

        let iconBytes = data.subdata(in: iconDataOff..<(iconDataOff + Int(chosen.size)))
        if iconBytes.count >= 8 && iconBytes.starts(with: [0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A]) {
            return "data:image/png;base64," + iconBytes.base64EncodedString()
        }

        // A single-icon .ico file: 6-byte ICONDIR, 16-byte ICONDIRENTRY, then the image.
        var ico = Data(capacity: 22 + iconBytes.count)
        ico.append(contentsOf: [0, 0, 1, 0, 1, 0])
        // The first 8 bytes of GRPICONDIRENTRY: width, height, colorCount, reserved, planes, bitCount.
        ico.append(data.subdata(in: bestEntryOffset..<(bestEntryOffset + 8)))
        // The payload's size, then its offset (22), 4 bytes each, little-endian.
        var sizeLE = UInt32(iconBytes.count).littleEndian
        var offsetLE = UInt32(22).littleEndian
        withUnsafeBytes(of: &sizeLE) { ico.append(contentsOf: $0) }
        withUnsafeBytes(of: &offsetLE) { ico.append(contentsOf: $0) }
        ico.append(iconBytes)
        return "data:image/x-icon;base64," + ico.base64EncodedString()
    }
}
