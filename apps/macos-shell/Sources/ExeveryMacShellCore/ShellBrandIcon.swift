import AppKit
import CoreGraphics
import Foundation
import ImageIO

/// The app's icon and its one-colour menu bar version, drawn as `ShellIdentity` says.
public enum ShellBrandIcon {
  public static func srgb(_ r: CGFloat, _ g: CGFloat, _ b: CGFloat, _ a: CGFloat = 1.0) -> CGColor {
    CGColor(srgbRed: r / 255.0, green: g / 255.0, blue: b / 255.0, alpha: a)
  }

  /// The icon, drawn. For an app without an icon file.
  public static func makeAppIconImage(size: NSSize = NSSize(width: 512, height: 512)) -> NSImage {
    let image = NSImage(size: size, flipped: true) { rect in
      guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
      ctx.saveGState()
      defer { ctx.restoreGState() }

      ctx.setAllowsAntialiasing(true)
      ctx.setShouldAntialias(true)
      ctx.interpolationQuality = .high
      ctx.scaleBy(x: rect.width / 1024.0, y: rect.height / 1024.0)

      // Body: macOS icon grid, 824 on a 1024 canvas.
      ctx.saveGState()
      ctx.addPath(superellipse(in: CGRect(x: 100, y: 100, width: 824, height: 824)))
      ctx.clip()
      let body = ShellIdentity.current.iconBody
      let colors = [body.top, body.bottom] as CFArray
      if let gradient = CGGradient(colorsSpace: CGColorSpace(name: CGColorSpace.sRGB), colors: colors, locations: [0, 1]) {
        ctx.drawLinearGradient(gradient, start: CGPoint(x: 512, y: 100), end: CGPoint(x: 512, y: 924), options: [])
      }
      ctx.restoreGState()

      ShellIdentity.current.drawIcon(ctx)

      return true
    }
    image.isTemplate = false
    return image
  }

  private static func superellipse(in rect: CGRect, exponent n: CGFloat = 5.0) -> CGPath {
    let path = CGMutablePath()
    let steps = 720
    for i in 0..<steps {
      let t = CGFloat(i) / CGFloat(steps) * 2 * .pi
      let (c, s) = (cos(t), sin(t))
      let point = CGPoint(
        x: rect.midX + rect.width / 2 * (c < 0 ? -1 : 1) * pow(abs(c), 2 / n),
        y: rect.midY + rect.height / 2 * (s < 0 ? -1 : 1) * pow(abs(s), 2 / n)
      )
      if i == 0 { path.move(to: point) } else { path.addLine(to: point) }
    }
    path.closeSubpath()
    return path
  }

  /// The app's icon file, or the drawn icon without one (`swift run`).
  public static func loadOrMakeAppIcon(bundle: Bundle = .main) -> NSImage {
    if let file = bundle.url(forResource: "AppIcon", withExtension: "icns"), let image = NSImage(contentsOf: file) {
      return image
    }
    return makeAppIconImage()
  }

  /// Writes the drawn icon as an `.icns` file, for the app's bundle.
  public static func writeIcon(to file: URL) throws {
    let sides = [16, 32, 64, 128, 256, 512, 1024]
    guard let destination = CGImageDestinationCreateWithURL(file as CFURL, "com.apple.icns" as CFString, sides.count, nil) else {
      throw CocoaError(.fileWriteUnknown)
    }
    for side in sides {
      guard let bitmap = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: side, pixelsHigh: side, bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true,
        isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)
      else { throw CocoaError(.fileWriteUnknown) }
      NSGraphicsContext.saveGraphicsState()
      NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: bitmap)
      makeAppIconImage(size: NSSize(width: side, height: side)).draw(in: NSRect(x: 0, y: 0, width: side, height: side))
      NSGraphicsContext.restoreGraphicsState()
      guard let image = bitmap.cgImage else { throw CocoaError(.fileWriteUnknown) }
      CGImageDestinationAddImage(destination, image, nil)
    }
    guard CGImageDestinationFinalize(destination) else { throw CocoaError(.fileWriteUnknown) }
  }

  /// The 18×18 pt (@1x/@2x) one-colour icon with `isTemplate = true`,
  /// so macOS automatically tints it for Dark Mode and Light Mode menu bars.
  public static func makeStatusBarTemplateIcon() -> NSImage {
    let size = NSSize(width: 18, height: 18)
    let image = NSImage(size: size, flipped: true) { rect in
      guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
      ctx.saveGState()
      defer { ctx.restoreGState() }

      ctx.setAllowsAntialiasing(true)
      ctx.setShouldAntialias(true)
      ctx.scaleBy(x: rect.width / 64.0, y: rect.height / 64.0)

      // No body: the menu bar is the background. A template image carries only alpha.
      ShellIdentity.current.drawMenuBarIcon(ctx)

      return true
    }
    image.isTemplate = true
    return image
  }

  /// Configures an `NSStatusBarButton` with the menu bar icon and empty title.
  @MainActor
  public static func configureStatusBarButton(
    _ button: NSStatusBarButton,
    toolTip: String
  ) {
    let statusIcon = makeStatusBarTemplateIcon()
    button.image = statusIcon
    button.title = ""
    button.imagePosition = .imageOnly
    button.toolTip = toolTip
    button.setAccessibilityLabel(toolTip)
  }
}
