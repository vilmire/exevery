import Foundation
#if canImport(AppKit)
import ImageIO
import UniformTypeIdentifiers
#endif

extension ShellHTTPBridge {
    func programEditError(_ error: Error, background: Bool) -> ShellHTTPResponse {
        switch error {
        case ProgramEdit.Failure.missing:
            return errorResponse(statusCode: 404, code: "registration_not_found", message: "Registered app not found.")
        case ProgramEdit.Failure.stale:
            return errorResponse(statusCode: 409, code: "registration_changed", message: "The selected app changed. Reopen its settings.")
        case ProgramEdit.Failure.invalid:
            return errorResponse(statusCode: 400, code: "invalid_background", message: "Unknown background or invalid position.")
        default:
            if background {
                return errorResponse(statusCode: 500, code: "background_save_failed", message: "Could not save the background.")
            }
            return errorResponse(statusCode: 500, code: "appearance_save_failed", message: "Could not save the app appearance.")
        }
    }

    func handleAppAppearance(body: Data?) -> ShellHTTPResponse {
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
            edit = try ProgramEdit(directory: instanceURL, file: ShellAppAppearance.file(in: instanceURL), fields: fields)
        } catch {
            return programEditError(error, background: false)
        }

        let name = (fields["name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        let environmentName = (fields["environment_name"] as? String)?.trimmingCharacters(in: .whitespacesAndNewlines)
        let iconAction = fields["icon_action"] as? String
        if iconAction == "current" {
            let appearance = ShellAppAppearance.load(from: instanceURL)
            let icon: Data?
            if let id = fields["registration_id"] as? String { icon = appearance.programs[id]?.icon }
            else { icon = appearance.app.icon }
            return jsonResponse(statusCode: 200, object: ["ok": true, "source": icon == nil ? "automatic" : "own"])
        }
        guard name != nil || environmentName != nil || iconAction != nil,
              [name, environmentName].compactMap({ $0 }).allSatisfy({ $0.count <= 80 && $0.rangeOfCharacter(from: .controlCharacters) == nil }),
              iconAction == nil || iconAction == "choose" || iconAction == "reset" else {
            return errorResponse(statusCode: 400, code: "invalid_appearance", message: "Enter a name of up to 80 characters or choose an icon action.")
        }

        var selectedIcon: Data?
        if iconAction == "choose" {
            guard let fileDialogProvider else {
                return errorResponse(statusCode: 503, code: "file_dialog_unavailable", message: "Native file dialog is not available in this shell.")
            }
            let selection = fileDialogProvider.selectPath(kind: .icon)
            guard !selection.cancelled, let path = selection.path else {
                return jsonResponse(statusCode: 200, object: ["ok": true, "cancelled": true])
            }
            guard let png = Self.appIconPNG(at: path) else {
                return errorResponse(statusCode: 400, code: "invalid_app_icon", message: "Select an image or a Windows executable containing an icon.")
            }
            selectedIcon = png
        }

        do {
            try edit.saveAppearance(name: name, environmentName: environmentName, changeIcon: iconAction != nil, icon: selectedIcon)
        } catch {
            return programEditError(error, background: false)
        }
        eventHub.publish(type: "instances.changed", payload: ["reason": "appearance", "instance_id": instanceID])
        var result: [String: Any] = ["ok": true]
        if let iconAction { result["source"] = iconAction == "reset" ? "automatic" : "own" }
        return jsonResponse(statusCode: 200, object: result)
    }

    static func appIconPNG(at path: String) -> Data? {
        #if canImport(AppKit)
        let url = URL(fileURLWithPath: path)
        let source: CGImageSource?
        if url.pathExtension.lowercased() == "exe" {
            let data = extractPEIconDataURL(fromExecutableAt: path)?.split(separator: ",", maxSplits: 1).last
                .flatMap { Data(base64Encoded: String($0)) }
            source = data.flatMap { CGImageSourceCreateWithData($0 as CFData, nil) }
        } else {
            source = CGImageSourceCreateWithURL(url as CFURL, nil)
        }
        guard let source, let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
            kCGImageSourceCreateThumbnailFromImageAlways: true,
            kCGImageSourceCreateThumbnailWithTransform: true,
            kCGImageSourceThumbnailMaxPixelSize: 256
        ] as CFDictionary) else { return nil }
        let bytes = NSMutableData()
        guard let output = CGImageDestinationCreateWithData(bytes as CFMutableData, UTType.png.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(output, image, nil)
        return CGImageDestinationFinalize(output) ? bytes as Data : nil
        #else
        return nil
        #endif
    }
}
