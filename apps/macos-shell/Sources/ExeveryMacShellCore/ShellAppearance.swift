import Foundation
#if canImport(AppKit)
import AppKit
#endif

/// Visual tokens for the surfaces the shell draws itself: the window, the launch
/// overlay, alerts and the status pages. The values mirror the web UI's palette.
public enum ShellAppearanceTokens {
    /// sRGB hex palette (`#rrggbb`) for one appearance (light or dark).
    public struct Palette: Equatable, Sendable {
        /// App canvas. Matches the web's `--bg`.
        public let background: String
        /// Raised card / panel surface.
        public let surface: String
        /// 1px hairline border used on cards and dividers.
        public let hairline: String
        /// Primary text.
        public let textPrimary: String
        /// Secondary / muted text.
        public let textSecondary: String
        /// Tertiary text for captions and technical metadata.
        public let textTertiary: String
        /// Subtle fill for code blocks, pills, and secondary controls.
        public let fillSubtle: String
        /// Primary button fill.
        public let buttonPrimary: String
        /// Primary button label.
        public let buttonPrimaryText: String
        /// Warning accent used by status-page glyphs.
        public let warning: String
        /// Error / destructive accent used by status-page glyphs.
        public let danger: String

        public init(
            background: String,
            surface: String,
            hairline: String,
            textPrimary: String,
            textSecondary: String,
            textTertiary: String,
            fillSubtle: String,
            buttonPrimary: String,
            buttonPrimaryText: String,
            warning: String,
            danger: String
        ) {
            self.background = background
            self.surface = surface
            self.hairline = hairline
            self.textPrimary = textPrimary
            self.textSecondary = textSecondary
            self.textTertiary = textTertiary
            self.fillSubtle = fillSubtle
            self.buttonPrimary = buttonPrimary
            self.buttonPrimaryText = buttonPrimaryText
            self.warning = warning
            self.danger = danger
        }
    }

    public static let dark = Palette(
        background: "#16171d",
        surface: "#22232c",
        hairline: "#383a45",
        textPrimary: "#f4f4f7",
        textSecondary: "#b0b3c1",
        textTertiary: "#b0b3c1",
        fillSubtle: "#30313b",
        buttonPrimary: "#fff6e5",
        buttonPrimaryText: "#1e1b4b",
        warning: "#f5a524",
        danger: "#ff6369"
    )

    public static let light = Palette(
        background: "#f7f7f9",
        surface: "#ffffff",
        hairline: "#e4e5eb",
        textPrimary: "#20222e",
        textSecondary: "#606474",
        textTertiary: "#606474",
        fillSubtle: "#f0f1f5",
        buttonPrimary: "#1e1b4b",
        buttonPrimaryText: "#fff6e5",
        warning: "#c27803",
        danger: "#dc2626"
    )

    /// 4pt spacing scale used for padding and stack gaps.
    public enum Spacing {
        public static let xxs: Double = 4
        public static let md: Double = 16
        public static let lg: Double = 24
    }

    /// Continuous corner radii.
    public enum Radius {
        public static let control: Double = 8
        public static let card: Double = 14
        public static let icon: Double = 16
    }

    /// Typographic scale in points.
    public enum Typography {
        public static let title: Double = 17
        public static let body: Double = 13
        public static let caption: Double = 11.5
        public static let mono: Double = 11.5
    }

    /// Parses `#rrggbb` into 0...1 sRGB components. Returns `nil` for malformed input.
    public static func rgbComponents(hex: String) -> (red: Double, green: Double, blue: Double)? {
        var value = hex.trimmingCharacters(in: .whitespacesAndNewlines)
        if value.hasPrefix("#") {
            value.removeFirst()
        }
        guard value.count == 6, let packed = UInt32(value, radix: 16) else {
            return nil
        }
        return (
            red: Double((packed >> 16) & 0xff) / 255.0,
            green: Double((packed >> 8) & 0xff) / 255.0,
            blue: Double(packed & 0xff) / 255.0
        )
    }
}

#if canImport(AppKit)
/// Dynamic (light/dark aware) AppKit colors derived from `ShellAppearanceTokens`.
public enum ShellAppearance {
    /// Window canvas colour, the web UI's `--bg` (apps/web-ui/src/tokens.css).
    public static var windowBackgroundColor: NSColor {
        dynamicColor(light: ShellAppearanceTokens.light.background, dark: ShellAppearanceTokens.dark.background)
    }

    public static var primaryTextColor: NSColor {
        dynamicColor(light: ShellAppearanceTokens.light.textPrimary, dark: ShellAppearanceTokens.dark.textPrimary)
    }

    public static var tertiaryTextColor: NSColor {
        dynamicColor(light: ShellAppearanceTokens.light.textTertiary, dark: ShellAppearanceTokens.dark.textTertiary)
    }

    public static func dynamicColor(light: String, dark: String) -> NSColor {
        let lightColor = color(hex: light)
        let darkColor = color(hex: dark)
        return NSColor(name: nil) { appearance in
            appearance.bestMatch(from: [.darkAqua, .aqua]) == .darkAqua ? darkColor : lightColor
        }
    }

    public static func color(hex: String) -> NSColor {
        guard let rgb = ShellAppearanceTokens.rgbComponents(hex: hex) else {
            return .windowBackgroundColor
        }
        return NSColor(srgbRed: rgb.red, green: rgb.green, blue: rgb.blue, alpha: 1.0)
    }
}
#endif

/// Content for a self-contained native status page (web UI unavailable, load
/// failure, invalid launch configuration). Every field is rendered HTML-escaped.
///
/// Callers must only pass safe, user-facing text: never bridge tokens, loopback
/// endpoint secrets, absolute local paths, or asset filenames.
public struct ShellStatusPage: Equatable, Sendable {
    public enum Tone: String, Equatable, Sendable {
        case warning
        case error
    }

    public let documentTitle: String
    public let brandName: String
    public let title: String
    public let message: String
    /// Short machine-readable reason shown in a monospaced pill (for example `bundle_not_built`).
    public let reasonCode: String?
    /// Optional developer hint lines rendered in a monospaced block.
    public let developerHints: [String]
    /// Label for the retry button. When `nil`, no button is rendered.
    public let retryLabel: String?
    public let tone: Tone
    /// BCP-47 language tag for the `<html lang>` attribute.
    public let languageTag: String

    public init(
        documentTitle: String,
        brandName: String,
        title: String,
        message: String,
        reasonCode: String? = nil,
        developerHints: [String] = [],
        retryLabel: String? = nil,
        tone: Tone = .warning,
        languageTag: String = "en"
    ) {
        self.documentTitle = documentTitle
        self.brandName = brandName
        self.title = title
        self.message = message
        self.reasonCode = reasonCode
        self.developerHints = developerHints
        self.retryLabel = retryLabel
        self.tone = tone
        self.languageTag = languageTag
    }
}

public enum ShellStatusPageRenderer {
    /// WKScriptMessageHandler name the retry button posts to.
    public static let actionHandlerName = "exeveryShellAction"
    /// Action identifier posted by the retry button.
    public static let retryAction = "retry"

    public static func html(for page: ShellStatusPage) -> String {
        let dark = ShellAppearanceTokens.dark
        let light = ShellAppearanceTokens.light
        let radius = ShellAppearanceTokens.Radius.self
        let type = ShellAppearanceTokens.Typography.self

        let reasonHTML = page.reasonCode.map { code in
            "<span class=\"pill\">\(escape(code))</span>"
        } ?? ""
        let hintsHTML: String
        if page.developerHints.isEmpty {
            hintsHTML = ""
        } else {
            let lines = page.developerHints.map { "<code>\(escape($0))</code>" }.joined(separator: "\n")
            hintsHTML = "<div class=\"hints\">\(lines)</div>"
        }
        let retryHTML = page.retryLabel.map { label in
            """
            <div class="actions"><button type="button" class="primary" autofocus onclick="exeveryShellRetry()">\(escape(label))</button></div>
            """
        } ?? ""
        let glyph: String
        switch page.tone {
        case .warning:
            glyph = #"<path d="M12 3.5 21.5 20h-19L12 3.5Z" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linejoin="round"/><path d="M12 10v4.5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/><circle cx="12" cy="17.25" r="1" fill="currentColor"/>"#
        case .error:
            glyph = #"<circle cx="12" cy="12" r="8.75" fill="none" stroke="currentColor" stroke-width="1.6"/><path d="M12 7.75v5" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"/><circle cx="12" cy="16" r="1" fill="currentColor"/>"#
        }

        return """
        <!doctype html>
        <html lang="\(escape(page.languageTag))">
          <head>
            <meta charset="utf-8">
            <meta name="viewport" content="width=device-width, initial-scale=1">
            <meta name="color-scheme" content="light dark">
            <title>\(escape(page.documentTitle))</title>
            <style>
              :root {
                color-scheme: light dark;
                --bg: \(light.background);
                --surface: \(light.surface);
                --hairline: \(light.hairline);
                --text: \(light.textPrimary);
                --text-2: \(light.textSecondary);
                --text-3: \(light.textTertiary);
                --fill: \(light.fillSubtle);
                --btn: \(light.buttonPrimary);
                --btn-text: \(light.buttonPrimaryText);
                --accent: \(light.warning);
                --danger: \(light.danger);
                --shadow: 0 1px 2px rgba(0,0,0,.04), 0 8px 24px rgba(0,0,0,.06);
              }
              @media (prefers-color-scheme: dark) {
                :root {
                  --bg: \(dark.background);
                  --surface: \(dark.surface);
                  --hairline: \(dark.hairline);
                  --text: \(dark.textPrimary);
                  --text-2: \(dark.textSecondary);
                  --text-3: \(dark.textTertiary);
                  --fill: \(dark.fillSubtle);
                  --btn: \(dark.buttonPrimary);
                  --btn-text: \(dark.buttonPrimaryText);
                  --accent: \(dark.warning);
                  --danger: \(dark.danger);
                  --shadow: 0 1px 2px rgba(0,0,0,.4), 0 12px 32px rgba(0,0,0,.35);
                }
              }
              * { box-sizing: border-box; }
              html, body { height: 100%; margin: 0; }
              body {
                display: flex;
                align-items: center;
                justify-content: center;
                padding: 56px 24px 24px;
                background: var(--bg);
                color: var(--text);
                font: \(Int(type.body))px/1.5 -apple-system, BlinkMacSystemFont, "SF Pro Text", "Helvetica Neue", sans-serif;
                -webkit-font-smoothing: antialiased;
                -webkit-user-select: none;
                user-select: none;
                cursor: default;
              }
              .card {
                width: 100%;
                max-width: 440px;
                padding: 28px 28px 24px;
                background: var(--surface);
                border: 1px solid var(--hairline);
                border-radius: \(Int(radius.card))px;
                box-shadow: var(--shadow);
              }
              .brand {
                display: flex;
                align-items: center;
                gap: 8px;
                margin-bottom: 20px;
                color: var(--text-3);
                font-size: \(type.caption)px;
                font-weight: 500;
                letter-spacing: .02em;
                text-transform: uppercase;
              }
              .glyph {
                display: inline-flex;
                align-items: center;
                justify-content: center;
                width: 36px;
                height: 36px;
                margin-bottom: 16px;
                border-radius: 10px;
                border: 1px solid var(--hairline);
                background: var(--fill);
                color: var(--accent);
              }
              .glyph svg { width: 20px; height: 20px; }
              .tone-error .glyph { color: var(--danger); }
              h1 {
                margin: 0 0 6px;
                font-size: \(Int(type.title))px;
                line-height: 1.3;
                font-weight: 600;
                letter-spacing: -.01em;
              }
              p { margin: 0; color: var(--text-2); }
              .pill {
                display: inline-block;
                margin-top: 14px;
                padding: 2px 8px;
                border-radius: 999px;
                border: 1px solid var(--hairline);
                background: var(--fill);
                color: var(--text-2);
                font: 500 \(type.caption)px/1.6 ui-monospace, "SF Mono", Menlo, monospace;
              }
              .hints {
                display: flex;
                flex-direction: column;
                gap: 4px;
                margin-top: 16px;
                padding: 10px 12px;
                border-radius: \(Int(radius.control))px;
                border: 1px solid var(--hairline);
                background: var(--fill);
              }
              code {
                color: var(--text-2);
                font: \(type.mono)px/1.55 ui-monospace, "SF Mono", Menlo, monospace;
                -webkit-user-select: text;
                user-select: text;
                white-space: pre-wrap;
                word-break: break-word;
              }
              .actions { display: flex; justify-content: flex-end; margin-top: 20px; }
              button.primary {
                appearance: none;
                height: 28px;
                padding: 0 14px;
                border: 0;
                border-radius: \(Int(radius.control))px;
                background: var(--btn);
                color: var(--btn-text);
                font: 500 \(Int(type.body))px/28px -apple-system, BlinkMacSystemFont, sans-serif;
                cursor: pointer;
                transition: opacity .12s ease, transform .12s ease;
              }
              button.primary:hover { opacity: .88; }
              button.primary:active { transform: scale(.98); opacity: .8; }
              button.primary:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }
              @media (prefers-reduced-motion: reduce) {
                button.primary { transition: none; }
              }
            </style>
          </head>
          <body class="tone-\(page.tone.rawValue)">
            <main class="card" role="alert">
              <div class="brand">\(escape(page.brandName))</div>
              <div class="glyph" aria-hidden="true"><svg viewBox="0 0 24 24">\(glyph)</svg></div>
              <h1>\(escape(page.title))</h1>
              <p>\(escape(page.message))</p>
              \(reasonHTML)
              \(hintsHTML)
              \(retryHTML)
            </main>
            <script>
              function exeveryShellRetry() {
                try {
                  window.webkit.messageHandlers.\(actionHandlerName).postMessage({ action: '\(retryAction)' });
                } catch (e) {
                  location.reload();
                }
              }
            </script>
          </body>
        </html>
        """
    }

    public static func escape(_ value: String) -> String {
        value
            .replacingOccurrences(of: "&", with: "&amp;")
            .replacingOccurrences(of: "<", with: "&lt;")
            .replacingOccurrences(of: ">", with: "&gt;")
            .replacingOccurrences(of: "\"", with: "&quot;")
            .replacingOccurrences(of: "'", with: "&#39;")
    }
}
