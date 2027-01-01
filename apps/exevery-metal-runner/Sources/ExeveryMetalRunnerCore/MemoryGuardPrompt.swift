import CoreFoundation
import Foundation

/// The question shown while `MemoryGuard` has a game paused. The runner has no
/// window and Exevery itself may be closed, so macOS shows it
/// (`CFUserNotification`).
public final class MemoryGuardPrompt {
    public enum Answer: Equatable { case resume, close }
    public struct Copy: Equatable { public let title, message, resume, close: String }

    static let copies: [String: Copy] = [
        "en": Copy(title: "%@ is paused", message: "Your Mac is almost out of memory. Close other apps, then continue from where you left off.", resume: "Continue", close: "Close Game"),
        "ko": Copy(title: "%@ 일시 정지", message: "Mac의 메모리가 거의 찼습니다. 다른 앱을 닫고 계속하면 하던 곳에서 이어집니다.", resume: "계속", close: "게임 닫기"),
        "ja": Copy(title: "%@ を一時停止しました", message: "Mac のメモリがほとんど残っていません。ほかのアプリを閉じて続けると、中断したところから再開します。", resume: "続ける", close: "ゲームを閉じる"),
        "zh-Hans": Copy(title: "%@ 已暂停", message: "Mac 的内存即将用尽。请关闭其他应用，然后从中断处继续。", resume: "继续", close: "关闭游戏"),
        "zh-Hant": Copy(title: "%@ 已暫停", message: "Mac 的記憶體即將用盡。請關閉其他應用程式，然後從中斷處繼續。", resume: "繼續", close: "關閉遊戲"),
        "de": Copy(title: "%@ ist angehalten", message: "Der Arbeitsspeicher deines Mac ist fast voll. Schließe andere Apps und spiele dann an derselben Stelle weiter.", resume: "Fortfahren", close: "Spiel beenden"),
        "fr": Copy(title: "%@ est en pause", message: "La mémoire de votre Mac est presque pleine. Fermez d’autres apps, puis reprenez où vous en étiez.", resume: "Continuer", close: "Fermer le jeu"),
        "es": Copy(title: "%@ está en pausa", message: "La memoria de tu Mac está casi llena. Cierra otras apps y continúa donde lo dejaste.", resume: "Continuar", close: "Cerrar juego"),
        "pt": Copy(title: "%@ está em pausa", message: "A memória do Mac está quase cheia. Feche outros apps e continue de onde parou.", resume: "Continuar", close: "Fechar jogo"),
        "ru": Copy(title: "Игра %@ приостановлена", message: "Память Mac почти заполнена. Закройте другие приложения и продолжите с того же места.", resume: "Продолжить", close: "Закрыть игру"),
    ]

    /// The first of the user's languages there is a translation for, else English.
    public static func copy(for languages: [String]) -> Copy {
        for language in languages {
            let parts = language.split(separator: "-").map(String.init)
            guard let base = parts.first else { continue }
            let traditional = parts.contains("Hant") || parts.contains("TW") || parts.contains("HK") || parts.contains("MO")
            if let copy = copies[base == "zh" ? (traditional ? "zh-Hant" : "zh-Hans") : base] { return copy }
        }
        return copies["en"]!
    }

    private let lock = NSLock()
    private var stored: Answer?
    private var notification: CFUserNotification?

    /// What the user chose; nil until they have.
    public var answer: Answer? { lock.lock(); defer { lock.unlock() }; return stored }

    init(game: String, languages: [String] = Locale.preferredLanguages) {
        let copy = Self.copy(for: languages)
        let name = game.lowercased().hasSuffix(".exe") ? String(game.dropLast(4)) : game
        let fields: [String: Any] = [
            kCFUserNotificationAlertHeaderKey as String: copy.title.replacingOccurrences(of: "%@", with: name),
            kCFUserNotificationAlertMessageKey as String: copy.message,
            kCFUserNotificationDefaultButtonTitleKey as String: copy.resume,
            kCFUserNotificationAlternateButtonTitleKey as String: copy.close,
        ]
        var error: Int32 = 0
        guard let shown = CFUserNotificationCreate(
            nil, 0, kCFUserNotificationCautionAlertLevel, &error, fields as CFDictionary), error == 0 else { return }
        notification = shown
        Thread.detachNewThread { [weak self] in
            var flags: CFOptionFlags = 0
            guard CFUserNotificationReceiveResponse(shown, 0, &flags) == 0 else { return }
            let choice: Answer? = switch flags & 0x3 {
            case kCFUserNotificationDefaultResponse: .resume
            case kCFUserNotificationAlternateResponse: .close
            default: nil
            }
            guard let self else { return }
            self.lock.lock(); self.stored = choice; self.lock.unlock()
        }
    }

    func dismiss() { if let notification { CFUserNotificationCancel(notification) } }
}
