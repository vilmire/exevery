import CoreGraphics
import Foundation
import Darwin
import ImageIO
import UniformTypeIdentifiers

extension ShellHTTPBridge {
    static let backgroundMaximumBytes = 64 * 1024 * 1024
    static let backgroundMaximumPixels = 120_000_000
    static let backgroundMinimumWidth = 640

    enum BackgroundRefusal: String, Error {
        case unreadable = "background_unreadable", tooLarge = "background_too_large", tooSmall = "background_too_small"

        var message: String {
            switch self {
            case .unreadable: "This file is not a picture Exevery can read."
            case .tooLarge: "This picture is too large. Choose one of up to 64 MB."
            case .tooSmall: "This picture is too small. Choose one at least 640 pixels wide."
            }
        }
    }

    /// `GET /library/background`. `picture` is the user's own, whether it is the one shown or not.
    func handleLibraryBackground(instanceID: String, registrationID: String?) -> ShellHTTPResponse {
        guard let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return errorResponse(statusCode: 400, code: "invalid_instance_id", message: "Invalid instance id.")
        }
        return jsonResponse(statusCode: 200, object: shown(
            ShellBackgrounds.load(from: instanceURL).programs[registrationID ?? ""] ?? ShellBackground(), instanceURL: instanceURL))
    }

    private func shown(_ background: ShellBackground, instanceURL: URL) -> [String: Any] {
        // Damaged or deleted by hand: as if there were none.
        let own = background.picture.flatMap { name -> String? in
            guard let file = ShellBackgrounds.file(name, in: instanceURL), let data = try? Data(contentsOf: file),
                  PictureCache.hash(data) == name else { return nil }
            return pictures.keep(data)
        }
        let source = background.source == .own && own == nil ? .automatic : background.source
        var object: [String: Any] = ["ok": true, "source": source.rawValue, "dim": background.dim]
        object["x"] = background.x
        object["y"] = background.y
        object["picture"] = own
        return object
    }

    /// `POST /library/background`: `choose` asks for a file, `use` takes the one
    /// at `path` (dropped on the window), `reset` forgets it all; without an
    /// `action`, the fields that are there change.
    func handleLibraryBackgroundSet(body: Data?) -> ShellHTTPResponse {
        guard let body, let fields = (try? JSONSerialization.jsonObject(with: body)) as? [String: Any],
              let instanceID = trimmedString("instance_id", in: fields),
              let instanceURL = ShellInstanceID.directoryURL(dataDirectory: config.context.dataDirectory, instanceID: instanceID) else {
            return errorResponse(statusCode: 400, code: "invalid_instance_id", message: "Select an app or Windows environment.")
        }
        guard FileManager.default.fileExists(atPath: instanceURL.appendingPathComponent("instance.json").path) else {
            return errorResponse(statusCode: 404, code: "instance_not_found", message: "Windows environment not found.")
        }
        let edit: ProgramEdit
        do {
            edit = try ProgramEdit(directory: instanceURL, file: ShellBackgrounds.list(in: instanceURL), fields: fields)
        } catch {
            return programEditError(error, background: true)
        }

        var picture: Data?
        var path: String?
        let action = fields["action"] as? String
        switch action {
        case nil, "reset": break
        case "use":
            path = fields["path"] as? String
            guard path?.hasPrefix("/") == true else {
                return errorResponse(statusCode: 400, code: "invalid_background", message: "Choose a picture.")
            }
        case "installed":
            guard let relative = fields["path"] as? String, fields["created_at"] is String,
                  fields["registrations_revision"] is String,
                  let target = Self.registration(fields["registration_id"] as? String, instanceURL:instanceURL)?["path"] as? String,
                  let data = Self.installedBackground(relative, target:target, instanceURL:instanceURL)
            else { return errorResponse(statusCode:400,code:"background_unreadable",message:BackgroundRefusal.unreadable.message) }
            picture = data
        case "choose":
            guard let fileDialogProvider else {
                return errorResponse(statusCode: 503, code: "file_dialog_unavailable", message: "Native file dialog is not available in this shell.")
            }
            let selection = fileDialogProvider.selectPath(kind: .picture)
            guard !selection.cancelled, let chosen = selection.path else {
                return jsonResponse(statusCode: 200, object: ["ok": true, "cancelled": true])
            }
            path = chosen
        default:
            return errorResponse(statusCode: 400, code: "invalid_background", message: "Unknown background action.")
        }
        if let path {
            switch Self.backgroundPicture(at: path) {
            case .success(let data): picture = data
            case .failure(let refusal): return errorResponse(statusCode: 400, code: refusal.rawValue, message: refusal.message)
            }
        }

        do {
            let result = try edit.saveBackground(reset: action == "reset", picture: picture) { background in
                if let source = fields["source"] {
                    guard let source = (source as? String).flatMap(ShellBackground.Source.init(rawValue:)),
                          source != .own || background.picture != nil || (action == "installed" && picture != nil) else { throw ProgramEdit.Failure.invalid }
                    background.source = source
                }
                for (name, limit) in [("x", 100), ("y", 100), ("dim", ShellBackground.maximumDim)] where fields[name] != nil {
                    guard let value = fields[name] as? Int, (0...limit).contains(value) else { throw ProgramEdit.Failure.invalid }
                    switch name {
                    case "x": background.x = value
                    case "y": background.y = value
                    default: background.dim = value
                    }
                }
            }
            eventHub.publish(type: "instances.changed", payload: ["reason": "background", "instance_id": instanceID])
            return jsonResponse(statusCode: 200, object: shown(result, instanceURL: instanceURL))
        } catch {
            return programEditError(error, background: true)
        }
    }

    /// Any picture macOS reads, decoded and written anew: nothing of the file but
    /// its picture is kept (a photo's place, for one), at the size a screen needs.
    static func backgroundPicture(at path: String) -> Result<Data, BackgroundRefusal> {
        // A link to a picture is as good as the picture; a folder or a device is not one.
        let url = URL(fileURLWithPath: path).resolvingSymlinksInPath()
        guard let values = try? url.resourceValues(forKeys: [.isRegularFileKey, .fileSizeKey]), values.isRegularFile == true,
              let size = values.fileSize, size > 0 else { return .failure(.unreadable) }
        guard size <= backgroundMaximumBytes else { return .failure(.tooLarge) }
        return backgroundPicture(source:CGImageSourceCreateWithURL(url as CFURL,nil))
    }

    /// An explicit recipe path is relative to the registered program. Never
    /// search the volume or follow a link supplied by an installer.
    static func installedBackground(_ relative:String, target:String, instanceURL:URL) -> Data? {
        let parts = target.replacingOccurrences(of:"\\",with:"/").split(separator:"/",omittingEmptySubsequences:false)
        let name = relative.split(separator:"/",omittingEmptySubsequences:false)
        guard parts.count >= 3, parts.first?.lowercased() == "c:", parts.last?.lowercased().hasSuffix(".exe") == true,
              parts[1].lowercased() != "windows", relative.utf8.count <= 320, (1...7).contains(name.count),
              ["png","jpeg","jpg","webp"].contains((relative as NSString).pathExtension.lowercased()),
              (Array(parts.dropFirst()) + name).allSatisfy({ !$0.isEmpty && !$0.hasPrefix(".") && !$0.contains(":") && !$0.contains("\\") && !$0.contains("\0") })
        else { return nil }
        let base = URL(fileURLWithPath:hostMetalPrefixPath(instanceURL:instanceURL))
        // Resolve only the trusted volume root. Foundation can spell /private/var
        // as /var, which O_NOFOLLOW_ANY correctly rejects as a symlink.
        guard let canonical = realpath(base.deletingLastPathComponent().path,nil) else { return nil }
        defer { free(canonical) }
        let folder = String(cString:canonical) + "/" + base.lastPathComponent + "/drive_c/"
            + parts.dropFirst().dropLast().joined(separator:"/")
        let fd = open(folder + "/" + relative,O_RDONLY | O_CLOEXEC | O_NONBLOCK | O_NOFOLLOW_ANY)
        guard fd >= 0 else { return nil }
        let handle = FileHandle(fileDescriptor:fd,closeOnDealloc:true)
        defer { try? handle.close() }
        var st = stat()
        guard fstat(fd,&st) == 0, st.st_mode & S_IFMT == S_IFREG, st.st_nlink == 1,
              st.st_size > 0, st.st_size <= backgroundMaximumBytes,
              let data = try? handle.read(upToCount:Int(st.st_size)+1), data.count == st.st_size,
              case .success(let picture) = backgroundPicture(source:CGImageSourceCreateWithData(data as CFData,nil))
        else { return nil }
        return picture
    }

    private static func backgroundPicture(source: CGImageSource?) -> Result<Data,BackgroundRefusal> {
        guard let source,
              let type = (CGImageSourceGetType(source) as String?).flatMap({ UTType($0) }), type.conforms(to: .image), !type.conforms(to: .pdf),
              let properties = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
              let width = properties[kCGImagePropertyPixelWidth] as? Int, let height = properties[kCGImagePropertyPixelHeight] as? Int,
              width > 0, height > 0 else { return .failure(.unreadable) }
        // Said by the file before any of it is decoded: a small file can claim to be enormous.
        guard width <= backgroundMaximumPixels / height else { return .failure(.tooLarge) }
        guard width >= backgroundMinimumWidth else { return .failure(.tooSmall) }
        guard let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: LibraryPictureSize.largest(.hero),
        ] as CFDictionary),
              let context = CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8, bytesPerRow: 0,
                                      space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.noneSkipLast.rawValue)
        else { return .failure(.unreadable) }
        // Clear parts show the app's navy.
        let whole = CGRect(x: 0, y: 0, width: image.width, height: image.height)
        context.setFillColor(CGColor(srgbRed: 19 / 255, green: 18 / 255, blue: 41 / 255, alpha: 1))
        context.fill(whole)
        context.draw(image, in: whole)
        let output = NSMutableData()
        guard let drawn = context.makeImage(),
              let destination = CGImageDestinationCreateWithData(output, UTType.jpeg.identifier as CFString, 1, nil) else { return .failure(.unreadable) }
        CGImageDestinationAddImage(destination, drawn, [kCGImageDestinationLossyCompressionQuality: 0.88] as CFDictionary)
        return CGImageDestinationFinalize(destination) ? .success(output as Data) : .failure(.unreadable)
    }
}
