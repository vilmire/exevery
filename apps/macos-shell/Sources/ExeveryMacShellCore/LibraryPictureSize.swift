import Foundation
import ImageIO
import UniformTypeIdentifiers

/// Pictures are decoded and written anew at the size a screen needs.
enum LibraryPictureSize {
    static func screenSized(_ data: Data, kind: LibraryArtworkKind) -> Data? {
        sized(data, pixels: largest(kind), type: kind == .logo ? .png : .jpeg)
    }

    static func largest(_ kind: LibraryArtworkKind) -> Int { kind == .hero ? 2560 : 960 }
    /// A card of the shelf, on a screen with two pixels to a point.
    static let cardPixels = 640

    static func sized(_ data: Data, pixels: Int, type: UTType) -> Data? {
        guard let source = CGImageSourceCreateWithData(data as CFData, nil),
              let image = CGImageSourceCreateThumbnailAtIndex(source, 0, [
                  kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceCreateThumbnailWithTransform: true,
                  kCGImageSourceThumbnailMaxPixelSize: pixels,
              ] as CFDictionary) else { return nil }
        let output = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(output, type.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(destination, image, [kCGImageDestinationLossyCompressionQuality: 0.88] as CFDictionary)
        return CGImageDestinationFinalize(destination) ? output as Data : nil
    }
}
