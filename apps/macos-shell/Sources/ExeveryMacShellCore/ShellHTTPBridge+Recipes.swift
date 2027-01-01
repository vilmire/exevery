import Darwin
import Foundation

/// Recipes as text files, so people can share one without a server. The page
/// never names a path: the user picks the file in a panel, only its text goes
/// to the page, and the page's parser decides whether it is a recipe.
extension ShellHTTPBridge {
    static let recipeFileMaximumBytes = 64 * 1024

    func handleRecipeOpen() -> ShellHTTPResponse {
        guard let fileDialogProvider else {
            return recipeDialogUnavailable()
        }
        let picked = fileDialogProvider.selectPath(kind: .recipe)
        guard !picked.cancelled, let path = picked.path else {
            return jsonResponse(statusCode: 200, object: ["ok": true, "cancelled": true, "text": ""])
        }
        guard let text = Self.recipeText(at: path) else {
            return errorResponse(statusCode: 422, code: "recipe_unreadable", message: "The file is not a recipe.")
        }
        return jsonResponse(statusCode: 200, object: ["ok": true, "cancelled": false, "text": text])
    }

    static func isRecipeFile(_ path: String) -> Bool {
        (path as NSString).pathExtension.lowercased() == "evrcp"
    }

    static func recipeText(at path: String) -> String? {
        // Finder may hand us a pipe or a link. Check the opened file before reading.
        let fd = Darwin.open(path, O_RDONLY | O_NONBLOCK | O_NOFOLLOW | O_CLOEXEC)
        guard fd >= 0 else { return nil }
        let handle = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        defer { try? handle.close() }
        var info = stat()
        guard fstat(fd, &info) == 0, (info.st_mode & S_IFMT) == S_IFREG,
              info.st_size <= recipeFileMaximumBytes,
              let data = try? handle.read(upToCount: recipeFileMaximumBytes + 1),
              data.count <= recipeFileMaximumBytes else { return nil }
        return String(data: data, encoding: .utf8)
    }

    func handleRecipeSave(body: Data?) -> ShellHTTPResponse {
        guard let body, body.count <= 2 * Self.recipeFileMaximumBytes, let payload = jsonObject(in: body),
              let text = payload["text"] as? String, !text.isEmpty,
              text.utf8.count <= Self.recipeFileMaximumBytes else {
            return errorResponse(statusCode: 400, code: "invalid_recipe", message: "Invalid recipe.")
        }
        for feature in features {
            if let refusal = feature.beforeRecipeExport(text, on: self) { return refusal }
        }
        guard let fileDialogProvider else {
            return recipeDialogUnavailable()
        }
        let picked = fileDialogProvider.selectSavePath(suggestedName: Self.recipeFileName(payload["name"] as? String ?? ""))
        guard !picked.cancelled, let path = picked.path else {
            return jsonResponse(statusCode: 200, object: ["ok": true, "cancelled": true])
        }
        do {
            try Data(text.utf8).write(to: URL(fileURLWithPath: path), options: .atomic)
        } catch {
            return errorResponse(statusCode: 500, code: "recipe_not_saved", message: "The file could not be saved.")
        }
        return jsonResponse(statusCode: 200, object: ["ok": true, "cancelled": false])
    }

    static func recipeFileName(_ name: String) -> String {
        let kept = name.unicodeScalars.filter {
            CharacterSet.alphanumerics.contains($0) || " _-+()".unicodeScalars.contains($0)
        }
        let stem = String(String.UnicodeScalarView(kept)).trimmingCharacters(in: .whitespaces)
        return (stem.isEmpty ? "Recipe" : String(stem.prefix(70))) + ".evrcp"
    }

    private func recipeDialogUnavailable() -> ShellHTTPResponse {
        errorResponse(statusCode: 503, code: "file_dialog_unavailable",
                      message: "Native file dialog is not available in this shell.")
    }
}
