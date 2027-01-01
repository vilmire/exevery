import AppKit
import UniformTypeIdentifiers
import Carbon
import Foundation
import ExeveryMacShellCore

public enum ShellBranding {
    public static var productName: String {
        if let envName = ProcessInfo.processInfo.environment["EXEVERY_PRODUCT_NAME"]?.trimmingCharacters(in: .whitespacesAndNewlines),
           !envName.isEmpty {
            return envName
        }
        if let display = (Bundle.main.object(forInfoDictionaryKey: "CFBundleDisplayName") as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
           !display.isEmpty,
           display != "ExeveryMacShell" {
            return display
        }
        if let bundleName = (Bundle.main.object(forInfoDictionaryKey: "CFBundleName") as? String)?.trimmingCharacters(in: .whitespacesAndNewlines),
           !bundleName.isEmpty,
           bundleName != "ExeveryMacShell" {
            return bundleName
        }
        return ShellIdentity.current.name
    }
}

enum ShellLocale: CaseIterable, RawRepresentable, Equatable {
    case en
    case ko
    case ja
    case zhHans
    case zhHant
    case de
    case fr
    case es
    case ptBR
    case ru

    static var zh: ShellLocale { .zhHans }

    var rawValue: String {
        switch self {
        case .en: return "en"
        case .ko: return "ko"
        case .ja: return "ja"
        case .zhHans: return "zh-Hans"
        case .zhHant: return "zh-Hant"
        case .de: return "de"
        case .fr: return "fr"
        case .es: return "es"
        case .ptBR: return "pt-BR"
        case .ru: return "ru"
        }
    }

    init?(rawValue: String) {
        let normalized = rawValue
            .trimmingCharacters(in: .whitespacesAndNewlines)
            .lowercased()
            .replacingOccurrences(of: "_", with: "-")
        guard !normalized.isEmpty else { return nil }
        if normalized == "zh-tw" || normalized == "zh-hk" || normalized == "zh-mo" || normalized.hasPrefix("zh-hant") {
            self = .zhHant
        } else if normalized == "zh" || normalized == "zh-cn" || normalized == "zh-sg" || normalized.hasPrefix("zh-hans") || normalized.hasPrefix("zh-") {
            self = .zhHans
        } else if normalized.hasPrefix("pt") {
            self = .ptBR
        } else if normalized.hasPrefix("ko") {
            self = .ko
        } else if normalized.hasPrefix("ja") {
            self = .ja
        } else if normalized.hasPrefix("de") {
            self = .de
        } else if normalized.hasPrefix("fr") {
            self = .fr
        } else if normalized.hasPrefix("es") {
            self = .es
        } else if normalized.hasPrefix("ru") {
            self = .ru
        } else if normalized.hasPrefix("en") {
            self = .en
        } else {
            return nil
        }
    }

    var displayLabel: String {
        switch self {
        case .en: return "English"
        case .ko: return "한국어 (Korean)"
        case .ja: return "日本語 (Japanese)"
        case .zhHans: return "简体中文 (Simplified Chinese)"
        case .zhHant: return "繁體中文 (Traditional Chinese)"
        case .de: return "Deutsch (German)"
        case .fr: return "Français (French)"
        case .es: return "Español (Spanish)"
        case .ptBR: return "Português (Brasil) (Brazilian Portuguese)"
        case .ru: return "Русский (Russian)"
        }
    }
}

struct ShellLocalizedStrings {
    let chooseButton: String
    let chooseFileMessage: String
    let chooseDownloadMessage: String
    let chooseFolderMessage: String
    let okButton: String
    let cancelButton: String
    let aboutExevery: String
    let openSourceNoticesMenu: String
    let hideExevery: String
    let hideOthers: String
    let showAll: String
    let quitExevery: String
    let fileMenu: String
    let containerMenu: String
    let openExeMenu: String
    let stopAllWarning: String
    let cleanContainersMenu: String
    let windowMenu: String
    let showMainWindow: String
    let helpMenu: String
    let help: String
    let minimizeWindow: String
    let languageMenu: String
    let editMenu: String
    let undo: String
    let redo: String
    let cut: String
    let copy: String
    let paste: String
    let selectAll: String
    let zoomWindow: String
    let launchLoadingCaption: String
    let webUIUnavailableTitle: String
    let webUIUnavailableMessage: String
    let webUILoadFailedTitle: String
    let webUILoadFailedMessage: String
    let webUILaunchRejectedTitle: String
    let webUILaunchRejectedMessage: String
    let retryButton: String
}

enum ShellLocalization {
    private static let defaultsKey = "exevery_locale"

    private static var dataProfile: ShellDataProfile {
        ShellDataProfile.resolve()
    }

    private static var preferences: ShellPreferenceStore {
        dataProfile.preferences()
    }

    static var current: ShellLocale {
        get {
            if let saved = dataProfile.resolveShellPreferenceString(forKey: defaultsKey, preferences: preferences),
               saved.trimmingCharacters(in: .whitespacesAndNewlines).lowercased() != "auto",
               let loc = ShellLocale(rawValue: saved) {
                return loc
            }
            return resolveLocale(from: Locale.preferredLanguages)
        }
        set {
            preferences.set(newValue.rawValue, forKey: defaultsKey)
        }
    }

    static func resolveLocale(from preferredLanguages: [String]) -> ShellLocale {
        for preferred in preferredLanguages {
            if let loc = ShellLocale(rawValue: preferred) {
                return loc
            }
        }
        return .en
    }

    static func strings(for locale: ShellLocale = current) -> ShellLocalizedStrings {
        let brand = ShellBranding.productName
        switch locale {
        case .ko:
            return ShellLocalizedStrings(
                chooseButton: "선택",
                chooseFileMessage: "Windows 실행 파일(.exe / .msi) 선택",
                chooseDownloadMessage: "받은 파일 선택",
                chooseFolderMessage: "앱 또는 설치 폴더 선택",
                okButton: "확인",
                cancelButton: "취소",
                aboutExevery: "\(brand) 정보",
                openSourceNoticesMenu: "오픈소스 고지…",
                hideExevery: "\(brand) 가리기",
                hideOthers: "기타 가리기",
                showAll: "모두 보기",
                quitExevery: "\(brand) 종료",
                fileMenu: "파일",
                containerMenu: "Windows 환경",
                openExeMenu: "실행 파일(.exe) 열기…",
                stopAllWarning: "실행 중인 모든 Windows 앱에서 저장하지 않은 변경 사항이 사라집니다.",
                cleanContainersMenu: "모든 Windows 환경 중지…",
                windowMenu: "윈도우",
                showMainWindow: "\(brand) 창 열기",
                helpMenu: "도움말",
                help: "\(brand) 도움말",
                minimizeWindow: "최소화",
                languageMenu: "언어",
                editMenu: "편집",
                undo: "실행 취소",
                redo: "실행 복귀",
                cut: "오려두기",
                copy: "복사하기",
                paste: "붙여넣기",
                selectAll: "전체 선택",
                zoomWindow: "확대/축소",
                launchLoadingCaption: "시작하는 중…",
                webUIUnavailableTitle: "인터페이스를 사용할 수 없음",
                webUIUnavailableMessage: "\(brand) 인터페이스 파일을 찾을 수 없습니다. 앱을 다시 설치하거나, 로컬에서 개발 중이라면 웹 UI를 다시 빌드하세요.",
                webUILoadFailedTitle: "인터페이스를 불러오지 못했습니다",
                webUILoadFailedMessage: "\(brand) 인터페이스에 연결할 수 없습니다. 잠시 후 다시 시도하세요.",
                webUILaunchRejectedTitle: "실행 구성이 거부됨",
                webUILaunchRejectedMessage: "\(brand) 인터페이스를 위한 안전한 로컬 요청을 만들 수 없습니다.",
                retryButton: "다시 시도"
            )
        case .en:
            return ShellLocalizedStrings(
                chooseButton: "Choose",
                chooseFileMessage: "Select Windows file (.exe / .msi)",
                chooseDownloadMessage: "Choose a downloaded file",
                chooseFolderMessage: "Select app or installer folder",
                okButton: "OK",
                cancelButton: "Cancel",
                aboutExevery: "About \(brand)",
                openSourceNoticesMenu: "Open Source Notices…",
                hideExevery: "Hide \(brand)",
                hideOthers: "Hide Others",
                showAll: "Show All",
                quitExevery: "Quit \(brand)",
                fileMenu: "File",
                containerMenu: "Windows Environments",
                openExeMenu: "Open Executable (.exe)…",
                stopAllWarning: "Unsaved changes in all running Windows apps will be lost.",
                cleanContainersMenu: "Stop All Windows Environments…",
                windowMenu: "Window",
                showMainWindow: "Show \(brand) Window",
                helpMenu: "Help",
                help: "\(brand) Help",
                minimizeWindow: "Minimize",
                languageMenu: "Language",
                editMenu: "Edit",
                undo: "Undo",
                redo: "Redo",
                cut: "Cut",
                copy: "Copy",
                paste: "Paste",
                selectAll: "Select All",
                zoomWindow: "Zoom",
                launchLoadingCaption: "Starting up…",
                webUIUnavailableTitle: "Interface unavailable",
                webUIUnavailableMessage: "\(brand) couldn’t find its interface files. Reinstall the app, or rebuild the web UI if you’re developing locally.",
                webUILoadFailedTitle: "Couldn’t load the interface",
                webUILoadFailedMessage: "\(brand) couldn’t reach its interface. Try again in a moment.",
                webUILaunchRejectedTitle: "Launch configuration rejected",
                webUILaunchRejectedMessage: "\(brand) couldn’t build a safe local request for its interface.",
                retryButton: "Try Again"
            )
        case .ja:
            return ShellLocalizedStrings(
                chooseButton: "選択",
                chooseFileMessage: "実行またはインストールする Windows ファイル (.exe / .msi) を選択してください。",
                chooseDownloadMessage: "ダウンロードしたファイルを選択",
                chooseFolderMessage: "インストールフォルダまたはポータブルゲーム/アプリフォルダを選択してください。",
                okButton: "OK",
                cancelButton: "キャンセル",
                aboutExevery: "\(brand) について",
                openSourceNoticesMenu: "オープンソースライセンス通知…",
                hideExevery: "\(brand) を隠す",
                hideOthers: "ほかを隠す",
                showAll: "すべてを表示",
                quitExevery: "\(brand) を終了",
                fileMenu: "ファイル",
                containerMenu: "Windows 環境",
                openExeMenu: "Windows 実行ファイル (.exe) を開く…",
                stopAllWarning: "起動中のすべての Windows アプリで未保存の変更が失われます。",
                cleanContainersMenu: "すべての Windows 環境を停止…",
                windowMenu: "ウインドウ",
                showMainWindow: "\(brand) メインウインドウを表示",
                helpMenu: "ヘルプ",
                help: "\(brand) ヘルプ",
                minimizeWindow: "しまう",
                languageMenu: "言語",
                editMenu: "編集",
                undo: "取り消す",
                redo: "やり直す",
                cut: "カット",
                copy: "コピー",
                paste: "ペースト",
                selectAll: "すべてを選択",
                zoomWindow: "拡大/縮小",
                launchLoadingCaption: "起動しています…",
                webUIUnavailableTitle: "インターフェイスを利用できません",
                webUIUnavailableMessage: "\(brand) のインターフェイスファイルが見つかりません。アプリを再インストールするか、ローカルで開発中の場合は Web UI を再ビルドしてください。",
                webUILoadFailedTitle: "インターフェイスを読み込めませんでした",
                webUILoadFailedMessage: "\(brand) のインターフェイスに接続できません。しばらくしてからもう一度お試しください。",
                webUILaunchRejectedTitle: "起動構成が拒否されました",
                webUILaunchRejectedMessage: "\(brand) のインターフェイス用に安全なローカルリクエストを作成できませんでした。",
                retryButton: "再試行"
            )
        case .zhHans:
            return ShellLocalizedStrings(
                chooseButton: "选择",
                chooseFileMessage: "请选择要运行或安装的 Windows 文件 (.exe / .msi)。",
                chooseDownloadMessage: "选择已下载的文件",
                chooseFolderMessage: "请选择安装文件夹或便携式游戏/应用文件夹。",
                okButton: "确定",
                cancelButton: "取消",
                aboutExevery: "关于 \(brand)",
                openSourceNoticesMenu: "开源软件许可声明…",
                hideExevery: "隐藏 \(brand)",
                hideOthers: "隐藏其他",
                showAll: "全部显示",
                quitExevery: "退出 \(brand)",
                fileMenu: "文件",
                containerMenu: "Windows 环境",
                openExeMenu: "打开 Windows 可执行文件 (.exe)…",
                stopAllWarning: "所有运行中的 Windows 应用都将丢失未保存的更改。",
                cleanContainersMenu: "停止所有 Windows 环境…",
                windowMenu: "窗口",
                showMainWindow: "显示 \(brand) 主窗口",
                helpMenu: "帮助",
                help: "\(brand) 帮助",
                minimizeWindow: "最小化",
                languageMenu: "语言",
                editMenu: "编辑",
                undo: "撤销",
                redo: "重做",
                cut: "剪切",
                copy: "拷贝",
                paste: "粘贴",
                selectAll: "全选",
                zoomWindow: "缩放",
                launchLoadingCaption: "正在启动…",
                webUIUnavailableTitle: "界面不可用",
                webUIUnavailableMessage: "\(brand) 找不到界面文件。请重新安装应用；如果正在本地开发，请重新构建 Web UI。",
                webUILoadFailedTitle: "无法加载界面",
                webUILoadFailedMessage: "\(brand) 无法连接到界面。请稍后重试。",
                webUILaunchRejectedTitle: "启动配置被拒绝",
                webUILaunchRejectedMessage: "\(brand) 无法为界面构建安全的本地请求。",
                retryButton: "重试"
            )
        case .zhHant:
            return ShellLocalizedStrings(
                chooseButton: "選擇",
                chooseFileMessage: "請選擇要執行或安裝的 Windows 檔案 (.exe / .msi)。",
                chooseDownloadMessage: "選擇已下載的檔案",
                chooseFolderMessage: "請選擇安裝資料夾或免安裝遊戲/應用程式資料夾。",
                okButton: "確定",
                cancelButton: "取消",
                aboutExevery: "關於 \(brand)",
                openSourceNoticesMenu: "開放原始碼授權聲明…",
                hideExevery: "隱藏 \(brand)",
                hideOthers: "隱藏其他",
                showAll: "顯示全部",
                quitExevery: "結束 \(brand)",
                fileMenu: "檔案",
                containerMenu: "Windows 環境",
                openExeMenu: "開啟 Windows 執行檔 (.exe)…",
                stopAllWarning: "所有執行中的 Windows 應用程式都會遺失未儲存的變更。",
                cleanContainersMenu: "停止所有 Windows 環境…",
                windowMenu: "視窗",
                showMainWindow: "顯示 \(brand) 主視窗",
                helpMenu: "說明",
                help: "\(brand) 說明",
                minimizeWindow: "最小化",
                languageMenu: "語言",
                editMenu: "編輯",
                undo: "還原",
                redo: "重做",
                cut: "剪下",
                copy: "拷貝",
                paste: "貼上",
                selectAll: "全選",
                zoomWindow: "縮放",
                launchLoadingCaption: "正在啟動…",
                webUIUnavailableTitle: "介面無法使用",
                webUIUnavailableMessage: "\(brand) 找不到介面檔案。請重新安裝應用程式；如果正在本機開發，請重新建置 Web UI。",
                webUILoadFailedTitle: "無法載入介面",
                webUILoadFailedMessage: "\(brand) 無法連線到介面。請稍後再試一次。",
                webUILaunchRejectedTitle: "啟動設定遭拒絕",
                webUILaunchRejectedMessage: "\(brand) 無法為介面建立安全的本機請求。",
                retryButton: "再試一次"
            )
        case .de:
            return ShellLocalizedStrings(
                chooseButton: "Auswählen",
                chooseFileMessage: "Windows-Datei (.exe / .msi) zum Ausführen oder Installieren auswählen.",
                chooseDownloadMessage: "Geladene Datei auswählen",
                chooseFolderMessage: "Installationsordner oder portablen Spiel-/App-Ordner auswählen.",
                okButton: "OK",
                cancelButton: "Abbrechen",
                aboutExevery: "Über \(brand)",
                openSourceNoticesMenu: "Open-Source-Hinweise…",
                hideExevery: "\(brand) ausblenden",
                hideOthers: "Andere ausblenden",
                showAll: "Alle einblenden",
                quitExevery: "\(brand) beenden",
                fileMenu: "Ablage",
                containerMenu: "Windows-Umgebungen",
                openExeMenu: "Windows-Programm (.exe) öffnen…",
                stopAllWarning: "Ungesicherte Änderungen in allen laufenden Windows-Apps gehen verloren.",
                cleanContainersMenu: "Alle Windows-Umgebungen stoppen…",
                windowMenu: "Fenster",
                showMainWindow: "\(brand)-Hauptfenster anzeigen",
                helpMenu: "Hilfe",
                help: "\(brand)-Hilfe",
                minimizeWindow: "Im Dock ablegen",
                languageMenu: "Sprache",
                editMenu: "Bearbeiten",
                undo: "Widerrufen",
                redo: "Wiederholen",
                cut: "Ausschneiden",
                copy: "Kopieren",
                paste: "Einsetzen",
                selectAll: "Alles auswählen",
                zoomWindow: "Zoomen",
                launchLoadingCaption: "Wird gestartet …",
                webUIUnavailableTitle: "Oberfläche nicht verfügbar",
                webUIUnavailableMessage: "\(brand) konnte seine Oberflächendateien nicht finden. Installiere die App neu oder erstelle die Web-UI neu, wenn du lokal entwickelst.",
                webUILoadFailedTitle: "Oberfläche konnte nicht geladen werden",
                webUILoadFailedMessage: "\(brand) kann seine Oberfläche nicht erreichen. Versuche es gleich noch einmal.",
                webUILaunchRejectedTitle: "Startkonfiguration abgelehnt",
                webUILaunchRejectedMessage: "\(brand) konnte keine sichere lokale Anfrage für seine Oberfläche erstellen.",
                retryButton: "Erneut versuchen"
            )
        case .fr:
            return ShellLocalizedStrings(
                chooseButton: "Choisir",
                chooseFileMessage: "Sélectionnez un fichier Windows (.exe / .msi) à exécuter ou installer.",
                chooseDownloadMessage: "Choisir un fichier téléchargé",
                chooseFolderMessage: "Sélectionnez un dossier d’installation ou d’application/jeu portable.",
                okButton: "OK",
                cancelButton: "Annuler",
                aboutExevery: "À propos de \(brand)",
                openSourceNoticesMenu: "Mentions relatives aux logiciels libres…",
                hideExevery: "Masquer \(brand)",
                hideOthers: "Masquer les autres",
                showAll: "Tout afficher",
                quitExevery: "Quitter \(brand)",
                fileMenu: "Fichier",
                containerMenu: "Environnements Windows",
                openExeMenu: "Ouvrir un exécutable Windows (.exe)…",
                stopAllWarning: "Les modifications non enregistrées de toutes les apps Windows ouvertes seront perdues.",
                cleanContainersMenu: "Arrêter tous les environnements Windows…",
                windowMenu: "Fenêtre",
                showMainWindow: "Afficher la fenêtre principale de \(brand)",
                helpMenu: "Aide",
                help: "Aide \(brand)",
                minimizeWindow: "Placer dans le Dock",
                languageMenu: "Langue",
                editMenu: "Édition",
                undo: "Annuler",
                redo: "Rétablir",
                cut: "Couper",
                copy: "Copier",
                paste: "Coller",
                selectAll: "Tout sélectionner",
                zoomWindow: "Réduire/agrandir",
                launchLoadingCaption: "Démarrage…",
                webUIUnavailableTitle: "Interface indisponible",
                webUIUnavailableMessage: "\(brand) ne trouve pas ses fichiers d’interface. Réinstallez l’app ou recompilez l’interface web si vous développez en local.",
                webUILoadFailedTitle: "Impossible de charger l’interface",
                webUILoadFailedMessage: "\(brand) ne parvient pas à joindre son interface. Réessayez dans un instant.",
                webUILaunchRejectedTitle: "Configuration de lancement refusée",
                webUILaunchRejectedMessage: "\(brand) n’a pas pu construire une requête locale sécurisée pour son interface.",
                retryButton: "Réessayer"
            )
        case .es:
            return ShellLocalizedStrings(
                chooseButton: "Seleccionar",
                chooseFileMessage: "Selecciona un archivo de Windows (.exe / .msi) para ejecutar o instalar.",
                chooseDownloadMessage: "Elegir un archivo descargado",
                chooseFolderMessage: "Selecciona una carpeta de instalación o de juego/aplicación portátil.",
                okButton: "Aceptar",
                cancelButton: "Cancelar",
                aboutExevery: "Acerca de \(brand)",
                openSourceNoticesMenu: "Avisos de código abierto…",
                hideExevery: "Ocultar \(brand)",
                hideOthers: "Ocultar otros",
                showAll: "Mostrar todo",
                quitExevery: "Salir de \(brand)",
                fileMenu: "Archivo",
                containerMenu: "Entornos de Windows",
                openExeMenu: "Abrir ejecutable de Windows (.exe)…",
                stopAllWarning: "Se perderán los cambios sin guardar en todas las aplicaciones de Windows abiertas.",
                cleanContainersMenu: "Detener todos los entornos de Windows…",
                windowMenu: "Ventana",
                showMainWindow: "Mostrar ventana principal de \(brand)",
                helpMenu: "Ayuda",
                help: "Ayuda de \(brand)",
                minimizeWindow: "Minimizar",
                languageMenu: "Idioma",
                editMenu: "Edición",
                undo: "Deshacer",
                redo: "Rehacer",
                cut: "Cortar",
                copy: "Copiar",
                paste: "Pegar",
                selectAll: "Seleccionar todo",
                zoomWindow: "Zoom",
                launchLoadingCaption: "Iniciando…",
                webUIUnavailableTitle: "Interfaz no disponible",
                webUIUnavailableMessage: "\(brand) no encuentra sus archivos de interfaz. Reinstala la app o vuelve a compilar la interfaz web si estás desarrollando en local.",
                webUILoadFailedTitle: "No se pudo cargar la interfaz",
                webUILoadFailedMessage: "\(brand) no puede conectar con su interfaz. Vuelve a intentarlo en un momento.",
                webUILaunchRejectedTitle: "Configuración de inicio rechazada",
                webUILaunchRejectedMessage: "\(brand) no pudo crear una solicitud local segura para su interfaz.",
                retryButton: "Reintentar"
            )
        case .ptBR:
            return ShellLocalizedStrings(
                chooseButton: "Escolher",
                chooseFileMessage: "Selecione um arquivo do Windows (.exe / .msi) para executar ou instalar.",
                chooseDownloadMessage: "Escolher um arquivo baixado",
                chooseFolderMessage: "Selecione uma pasta de instalação ou de jogo/aplicativo portátil.",
                okButton: "OK",
                cancelButton: "Cancelar",
                aboutExevery: "Sobre o \(brand)",
                openSourceNoticesMenu: "Avisos de código aberto…",
                hideExevery: "Ocultar \(brand)",
                hideOthers: "Ocultar outros",
                showAll: "Mostrar tudo",
                quitExevery: "Encerrar \(brand)",
                fileMenu: "Arquivo",
                containerMenu: "Ambientes Windows",
                openExeMenu: "Abrir executável do Windows (.exe)…",
                stopAllWarning: "As alterações não salvas em todos os apps Windows em execução serão perdidas.",
                cleanContainersMenu: "Parar todos os ambientes Windows…",
                windowMenu: "Janela",
                showMainWindow: "Mostrar janela principal do \(brand)",
                helpMenu: "Ajuda",
                help: "Ajuda do \(brand)",
                minimizeWindow: "Minimizar",
                languageMenu: "Idioma",
                editMenu: "Editar",
                undo: "Desfazer",
                redo: "Refazer",
                cut: "Recortar",
                copy: "Copiar",
                paste: "Colar",
                selectAll: "Selecionar Tudo",
                zoomWindow: "Zoom",
                launchLoadingCaption: "Iniciando…",
                webUIUnavailableTitle: "Interface indisponível",
                webUIUnavailableMessage: "O \(brand) não encontrou os arquivos da interface. Reinstale o app ou recompile a interface web se estiver desenvolvendo localmente.",
                webUILoadFailedTitle: "Não foi possível carregar a interface",
                webUILoadFailedMessage: "O \(brand) não consegue acessar a interface. Tente novamente em instantes.",
                webUILaunchRejectedTitle: "Configuração de inicialização rejeitada",
                webUILaunchRejectedMessage: "O \(brand) não conseguiu criar uma solicitação local segura para a interface.",
                retryButton: "Tentar Novamente"
            )
        case .ru:
            return ShellLocalizedStrings(
                chooseButton: "Выбрать",
                chooseFileMessage: "Выберите файл Windows (.exe / .msi) для запуска или установки.",
                chooseDownloadMessage: "Выберите скачанный файл",
                chooseFolderMessage: "Выберите папку установки или папку портативной игры/программы.",
                okButton: "ОК",
                cancelButton: "Отмена",
                aboutExevery: "О программе \(brand)",
                openSourceNoticesMenu: "Уведомления об открытом ПО…",
                hideExevery: "Скрыть \(brand)",
                hideOthers: "Скрыть остальные",
                showAll: "Показать все",
                quitExevery: "Завершить \(brand)",
                fileMenu: "Файл",
                containerMenu: "Среды Windows",
                openExeMenu: "Открыть исполняемый файл Windows (.exe)…",
                stopAllWarning: "Несохранённые изменения во всех запущенных приложениях Windows будут потеряны.",
                cleanContainersMenu: "Остановить все среды Windows…",
                windowMenu: "Окно",
                showMainWindow: "Показать главное окно \(brand)",
                helpMenu: "Справка",
                help: "Справка \(brand)",
                minimizeWindow: "Свернуть",
                languageMenu: "Язык",
                editMenu: "Правка",
                undo: "Отменить",
                redo: "Повторить",
                cut: "Вырезать",
                copy: "Скопировать",
                paste: "Вставить",
                selectAll: "Выбрать все",
                zoomWindow: "Изменить масштаб",
                launchLoadingCaption: "Запуск…",
                webUIUnavailableTitle: "Интерфейс недоступен",
                webUIUnavailableMessage: "\(brand) не удалось найти файлы интерфейса. Переустановите приложение или пересоберите веб-интерфейс, если ведёте локальную разработку.",
                webUILoadFailedTitle: "Не удалось загрузить интерфейс",
                webUILoadFailedMessage: "\(brand) не удаётся подключиться к интерфейсу. Повторите попытку чуть позже.",
                webUILaunchRejectedTitle: "Конфигурация запуска отклонена",
                webUILaunchRejectedMessage: "\(brand) не удалось сформировать безопасный локальный запрос к интерфейсу.",
                retryButton: "Повторить"
            )
        }
    }
}

final class MacOpenPanelFileDialogProvider: ShellFileDialogProvider {
    func selectPath(kind: ShellFileDialogKind) -> ShellFileDialogResult {
        if Thread.isMainThread {
            return MainActor.assumeIsolated {
                Self.runPanel(kind: kind, initialDirectoryURL: nil)
            }
        }
        return DispatchQueue.main.sync {
            MainActor.assumeIsolated {
                Self.runPanel(kind: kind, initialDirectoryURL: nil)
            }
        }
    }

    func selectExternalDrivePath() -> ShellFileDialogResult {
        let volumesURL = URL(fileURLWithPath: "/Volumes", isDirectory: true)
        if Thread.isMainThread {
            return MainActor.assumeIsolated {
                Self.runPanel(kind: .folder, initialDirectoryURL: volumesURL)
            }
        }
        return DispatchQueue.main.sync {
            MainActor.assumeIsolated {
                Self.runPanel(kind: .folder, initialDirectoryURL: volumesURL)
            }
        }
    }

    func selectProgramPath(startingIn directory: String?) -> ShellFileDialogResult {
        selectWindowsPath(startingIn: directory, extensions: ["exe"])
    }

    func selectRegistrationPath(startingIn directory: String?) -> ShellFileDialogResult {
        selectWindowsPath(startingIn: directory, extensions: ["exe", "lnk"])
    }

    func selectSavePath(suggestedName: String) -> ShellFileDialogResult {
        if Thread.isMainThread {
            return MainActor.assumeIsolated { Self.runSavePanel(suggestedName: suggestedName) }
        }
        return DispatchQueue.main.sync {
            MainActor.assumeIsolated { Self.runSavePanel(suggestedName: suggestedName) }
        }
    }

    @MainActor
    private static func runSavePanel(suggestedName: String) -> ShellFileDialogResult {
        let panel = NSSavePanel()
        if (suggestedName as NSString).pathExtension == "evrcp" {
            panel.allowedContentTypes = [UTType(exportedAs: "com.exevery.recipe", conformingTo: .utf8PlainText)]
        }
        panel.nameFieldStringValue = suggestedName
        panel.canCreateDirectories = true
        NSApp.activate(ignoringOtherApps: true)
        guard panel.runModal() == .OK, let url = panel.url else {
            return ShellFileDialogResult(path: nil, cancelled: true)
        }
        return ShellFileDialogResult(path: url.path, cancelled: false)
    }

    private func selectWindowsPath(startingIn directory: String?, extensions: [String]) -> ShellFileDialogResult {
        let start = directory.map { URL(fileURLWithPath: $0, isDirectory: true) }
        if Thread.isMainThread {
            return MainActor.assumeIsolated {
                Self.runPanel(kind: .file, initialDirectoryURL: start, extensions: extensions)
            }
        }
        return DispatchQueue.main.sync {
            MainActor.assumeIsolated {
                Self.runPanel(kind: .file, initialDirectoryURL: start, extensions: extensions)
            }
        }
    }

    @MainActor
    private static func runPanel(
        kind: ShellFileDialogKind,
        initialDirectoryURL: URL?,
        extensions: [String] = []
    ) -> ShellFileDialogResult {
        let strings = ShellLocalization.strings()
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = false
        // A library can be registered in a newly created empty directory.
        panel.canCreateDirectories = kind == .folder
        panel.resolvesAliases = true
        panel.canChooseFiles = kind != .folder
        panel.canChooseDirectories = kind == .folder
        if let initialDirectoryURL {
            panel.directoryURL = initialDirectoryURL
        }
        if !extensions.isEmpty {
            panel.allowedContentTypes = extensions.compactMap { UTType(filenameExtension: $0) }
        }
        if kind == .icon {
            panel.allowedContentTypes = [.image] + ["ico", "exe"].compactMap { UTType(filenameExtension: $0) }
        }
        if kind == .picture { panel.allowedContentTypes = [.image] }
        panel.prompt = strings.chooseButton
        switch kind {
        case .folder: panel.message = strings.chooseFolderMessage
        case .download:
            panel.message = strings.chooseDownloadMessage
            panel.directoryURL = FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask).first
        case .file: panel.message = strings.chooseFileMessage
        case .icon, .picture, .recipe: break
        }

        // A panel run while another app is active opens behind that app's windows.
        NSApp.activate(ignoringOtherApps: true)
        guard panel.runModal() == .OK, let url = panel.url else {
            return ShellFileDialogResult(path: nil, cancelled: true)
        }
        return ShellFileDialogResult(path: url.path, cancelled: false)
    }
}

/// A part of the app may take the title bar away; the window still takes keys and controllers then.
private final class MainWindow: NSWindow {
    // Move the native controls with their tracking area. AppKit repositions
    // this row on resize and on returning from full screen or a borderless view.
    func alignWindowControls() {
        guard styleMask.contains([.titled, .fullSizeContentView]), !styleMask.contains(.fullScreen),
              toolbar == nil, let contentView, let close = standardWindowButton(.closeButton),
              let row = close.superview, let strip = row.superview, let parent = strip.superview,
              standardWindowButton(.miniaturizeButton)?.superview === row,
              standardWindowButton(.zoomButton)?.superview === row,
              !close.isHiddenOrHasHiddenAncestor, !contentView.isDescendant(of: strip),
              strip.frame.height > 0, strip.frame.height <= ShellWindowDragRegionPolicy.headerDragHeightPoints
        else { return }
        let top = contentView.convert(contentView.bounds, to: nil).maxY
        let center = close.convert(close.bounds, to: nil).midY
        let dy = ShellWindowDragRegionPolicy.buttonRowOffset(centerFromTop: top - center, flipped: parent.isFlipped)
        if dy != 0 { strip.setFrameOrigin(NSPoint(x: strip.frame.minX, y: strip.frame.minY + dy)) }
        // Beside the row, macOS draws the window's outline in this strip. It stays at the top edge.
        for view in strip.subviews where view !== row {
            let y = parent.isFlipped ? parent.bounds.minY : parent.bounds.maxY - view.frame.height
            let origin = strip.convert(NSRect(origin: NSPoint(x: 0, y: y), size: view.frame.size), from: parent).origin
            if view.frame.minY != origin.y { view.setFrameOrigin(NSPoint(x: view.frame.minX, y: origin.y)) }
        }
    }

    override var canBecomeKey: Bool { true }
    override var canBecomeMain: Bool { true }
}

/// The app. A program that adds features of its own starts it with them.
@MainActor
public final class ExeveryMacShellApp: NSObject, NSApplicationDelegate, NSWindowDelegate, ShellAppHost {
    private static var retainedDelegate: ExeveryMacShellApp?
    private var window: NSWindow?
    private var isolatedWindowFramePrefs: ShellPreferenceStore?
    private var viewController: WebViewHostViewController?
    private var shellHTTPListener: ShellHTTPListener?
    private var statusItem: NSStatusItem?
    private var earlyOpenFilePaths: [String] = []
    /// Launcher links that arrived before the bridge was up (a link can be
    /// what launches the app).
    private var earlyLauncherLinks: [String] = []
    private var emergencyHotKeyHandlerRef: EventHandlerRef?
    private var emergencyEscapeHotKeyRef: EventHotKeyRef?
    private var emergencyKHotKeyRef: EventHotKeyRef?

    private static var features: [any ShellBridgeFeature] = []
    private static var parts: [any ShellAppPart] = []
    /// Of the app's own global keys.
    nonisolated static let keySignature: OSType = 0x4558_4556

    public static func main(
        identity: ShellIdentity = .community, features: [any ShellBridgeFeature] = [], parts: [any ShellAppPart] = []
    ) {
        ShellIdentity.current = identity
        // What this build of the shell carries, for a packaging check; opens no window.
        if CommandLine.arguments.contains("--list-features") {
            features.forEach { print(type(of: $0)) }
            parts.forEach { print(type(of: $0)) }
            return
        }
        // For scripts/build-app.sh.
        if let flag = CommandLine.arguments.firstIndex(of: "--write-icon"), flag + 1 < CommandLine.arguments.count {
            do { try ShellBrandIcon.writeIcon(to: URL(fileURLWithPath: CommandLine.arguments[flag + 1])) } catch {
                fputs("The icon could not be written: \(error.localizedDescription)\n", stderr)
                exit(1)
            }
            return
        }
        self.features = features
        self.parts = parts
        ShellLogFile.redirectStderrIfDetached()
        let app = NSApplication.shared
        let delegate = ExeveryMacShellApp()
        retainedDelegate = delegate
        app.delegate = delegate
        app.setActivationPolicy(parts.contains(where: \.startsWithoutWindow) ? .accessory : .regular)
        app.run()
    }

    private static func terminateStaleShellProcesses() {
        // An app with its own data folder or bridge port leaves the one the
        // person is using alone.
        let environment = ProcessInfo.processInfo.environment
        if environment["EXEVERY_DATA_DIR"] != nil || environment["EXEVERY_BRIDGE_PORT"] != nil { return }
        let currentPID = ProcessInfo.processInfo.processIdentifier
        let currentBundleID = Bundle.main.bundleIdentifier
        for running in NSWorkspace.shared.runningApplications where running.processIdentifier != currentPID {
            let matchesBundle = currentBundleID != nil && running.bundleIdentifier == currentBundleID
            // A build run without a bundle. Another app of this shell has one of its own.
            let matchesExe = running.bundleIdentifier == nil
                && running.executableURL?.lastPathComponent == CommandLine.arguments[0].split(separator: "/").last.map(String.init)
            if matchesBundle || matchesExe {
                _ = running.terminate()
                _ = running.forceTerminate()
            }
        }
    }

    public func applicationDidFinishLaunching(_ notification: Notification) {
        if InstallerDiskPrompt.offerToInstall() { return }
        if !Self.parts.contains(where: \.startsWithoutWindow) { Self.terminateStaleShellProcesses() }
        let packageDirectory = ShellRuntimePaths.packageDirectory()
        Self.applyApplicationIcon()
        let loadTarget: WebUILoadTarget
        do {
            loadTarget = try WebUILoadingStrategy.resolve(packageDirectory: packageDirectory)
        } catch {
            loadTarget = .bundledFile(WebUILoadingStrategy.webUIDistIndexURL(packageDirectory: packageDirectory))
            NSLog("ExeveryMacShell web UI load target fallback after error: \(String(describing: error))")
        }

        ShellDisplays.shared.start(dataDirectory: ShellRuntimePaths.defaultBridgeContext(packageDirectory: packageDirectory).dataDirectory)
        let bridgeStartup = Self.startShellHTTPBridge(packageDirectory: packageDirectory)
        shellHTTPListener = bridgeStartup.listener
        if let listener = shellHTTPListener {
            earlyLauncherLinks.forEach { listener.openLauncherLink($0) }
            earlyLauncherLinks.removeAll()
        }
        if !earlyOpenFilePaths.isEmpty {
            shellHTTPListener?.notifyOpenFiles(earlyOpenFilePaths)
            earlyOpenFilePaths.removeAll()
        }

        let bridgeConfig = BridgeSecurityConfig(token: bridgeStartup.token)
        let viewController = WebViewHostViewController(
            loadTarget: loadTarget,
            bridgeConfig: bridgeConfig,
            bridgeLaunchConfig: bridgeStartup.webUIBridgeLaunchConfig,
            bridge: MockShellBridge(),
            parts: Self.parts
        )
        viewController.onLocaleChange = { [weak self] locale in
            guard let self else { return }
            ShellLocalization.current = locale
            self.rebuildMainMenu()
            self.rebuildStatusBarItem()
        }
        self.viewController = viewController
        ShellDisplays.shared.offered = { [weak viewController] display in
            viewController?.offerDisplay(display, overGame: ShellGameScreen.program != nil)
        }
        ShellDisplays.shared.changed = { [weak viewController] in
            DisplayOffer.shared.check()
            viewController?.displaysChanged()
        }
        Self.parts.forEach { $0.attach(to: self) }
        rebuildStatusBarItem()
        registerEmergencyGlobalHotKeys()
        if emergencyHotKeyHandlerRef != nil { Self.parts.forEach { $0.keysReady() } }
        rebuildMainMenu()

        let defaultContentSize = NSSize(
            width: ShellWindowPresentation.defaultWidth,
            height: ShellWindowPresentation.defaultHeight
        )
        let minimumContentSize = NSSize(
            width: ShellWindowPresentation.minimumWidth,
            height: ShellWindowPresentation.minimumHeight
        )
        let window = MainWindow(
            contentRect: NSRect(origin: .zero, size: defaultContentSize),
            styleMask: [.titled, .closable, .miniaturizable, .resizable, .fullSizeContentView],
            backing: .buffered,
            defer: false
        )
        window.title = ShellBranding.productName
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.appearance = nil
        // Matches the web UI's --bg, as do the launch overlay and the status pages.
        window.backgroundColor = ShellAppearance.windowBackgroundColor
        // A single window: no tab bar and no tab menu items.
        window.tabbingMode = .disallowed
        window.isReleasedWhenClosed = false
        window.minSize = window.frameRect(forContentRect: NSRect(origin: .zero, size: minimumContentSize)).size
        window.contentViewController = viewController
        // A view controller whose WKWebView starts at zero size can shrink the window to its
        // title bar, so set the content size again before centring.
        window.setContentSize(defaultContentSize)
        window.center()
        let dataProfile = ShellDataProfile.resolve()
        let prefs = dataProfile.preferences()
        if let autosaveName = ShellMainWindowFramePolicy.systemAutosaveName(for: dataProfile) {
            // The default data folder: AppKit keeps the frame in the app's preferences.
            window.setFrameAutosaveName(autosaveName)
        } else {
            // An explicit EXEVERY_DATA_DIR: the frame is in shell-native-preferences.plist in that folder.
            isolatedWindowFramePrefs = prefs
            if let frameString = prefs.string(forKey: ShellPreferenceStore.mainWindowFrameKey) {
                let saved = NSRectFromString(frameString)
                if saved.width >= window.minSize.width, saved.height >= window.minSize.height {
                    window.setFrame(saved, display: false)
                }
            }
        }
        if window.frame.width < window.minSize.width || window.frame.height < window.minSize.height {
            window.setContentSize(defaultContentSize)
            window.center()
        }
        self.window = window
        // AppKit resets the button row on resize with either frame storage policy.
        window.delegate = self
        window.alignWindowControls()
        // macOS brings an app it opens forward by itself. When it does not, this one was opened in the
        // background (`open -g`, a login item): behind everything until the user brings it forward. In
        // front of a full-screen game it would take the game out of full screen.
        let silent = Self.parts.contains(where: \.startsWithoutWindow)
        openedBehind = silent || (!NSApp.isActive && ShellShortcutLauncher.openableShellApp() != nil)
        if openedBehind {
            Self.parts.forEach { $0.openedBehind() }
            if !silent { window.orderBack(nil) }
        } else {
            window.makeKeyAndOrderFront(nil)
            window.orderFrontRegardless()
        }
        ShellGameHandoff.shared.returned = { [weak self] in
            // Back from a game to where it was started. In the normal window macOS decides, as for any app.
            guard let self, Self.parts.contains(where: \.coversScreen) else { return }
            showMainWindowFromMenu(nil)
            // A launcher in front may not yield, and macOS then refuses. Opening the app again is allowed.
            Task { @MainActor in
                try? await Task.sleep(for: .milliseconds(300))
                guard !NSApp.isActive else { return }
                let options = NSWorkspace.OpenConfiguration()
                options.activates = true
                _ = try? await NSWorkspace.shared.openApplication(at: Bundle.main.bundleURL, configuration: options)
            }
        }
        ShellGameHandoff.shared.start()
        guard !openedBehind else { return }
        if #available(macOS 14.0, *) {
            NSApp.activate()
        } else {
            NSApp.activate(ignoringOtherApps: true)
        }
    }

    private var openedBehind = false
    public func applicationDidBecomeActive(_ notification: Notification) {
        guard openedBehind, NSApp.activationPolicy() == .regular else { return }
        openedBehind = false
        window?.makeKeyAndOrderFront(nil)
        Self.parts.forEach { $0.broughtForward() }
    }


    @objc private func showAbout(_ sender: Any?) {
        var options: [NSApplication.AboutPanelOptionKey: Any] = [:]
        if let about = ShellIdentity.current.about {
            options[.credits] = NSAttributedString(
                string: about,
                attributes: [.font: NSFont.systemFont(ofSize: NSFont.smallSystemFontSize), .foregroundColor: NSColor.secondaryLabelColor])
        }
        NSApp.orderFrontStandardAboutPanel(options: options)
    }

    private func rebuildMainMenu() {
        let s = ShellLocalization.strings()
        let curLocale = ShellLocalization.current

        let mainMenu = NSMenu()

        let appMenuItem = NSMenuItem()
        mainMenu.addItem(appMenuItem)
        let appMenu = NSMenu()
        appMenu.addItem(withTitle: s.aboutExevery, action: #selector(showAbout(_:)), keyEquivalent: "").target = self
        let noticesItem = NSMenuItem(title: s.openSourceNoticesMenu, action: #selector(openOpenSourceNoticesFromMenu(_:)), keyEquivalent: "")
        noticesItem.target = self
        appMenu.addItem(noticesItem)
        appMenu.addItem(NSMenuItem.separator())
        appMenu.addItem(withTitle: s.hideExevery, action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        let hideOthersItem = appMenu.addItem(withTitle: s.hideOthers, action: #selector(NSApplication.hideOtherApplications(_:)), keyEquivalent: "h")
        hideOthersItem.keyEquivalentModifierMask = [.command, .option]
        appMenu.addItem(withTitle: s.showAll, action: #selector(NSApplication.unhideAllApplications(_:)), keyEquivalent: "")
        appMenu.addItem(NSMenuItem.separator())
        appMenu.addItem(withTitle: s.quitExevery, action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        appMenuItem.submenu = appMenu

        let fileMenuItem = NSMenuItem()
        mainMenu.addItem(fileMenuItem)
        let fileMenu = NSMenu(title: s.fileMenu)
        let openExeItem = NSMenuItem(title: s.openExeMenu, action: #selector(openExecutableFromMenu(_:)), keyEquivalent: "o")
        openExeItem.target = self
        fileMenu.addItem(openExeItem)
        Self.parts.flatMap(\.fileMenuItems).forEach(fileMenu.addItem)
        fileMenuItem.submenu = fileMenu

        // The Edit menu sends the standard keys (⌘Z/⇧⌘Z/⌘X/⌘C/⌘V/⌘A) through the responder
        // chain, so inputs in the web UI behave natively.
        let editMenuItem = NSMenuItem()
        mainMenu.addItem(editMenuItem)
        let editMenu = NSMenu(title: s.editMenu)
        editMenu.addItem(withTitle: s.undo, action: Selector(("undo:")), keyEquivalent: "z")
        let redoItem = editMenu.addItem(withTitle: s.redo, action: Selector(("redo:")), keyEquivalent: "z")
        redoItem.keyEquivalentModifierMask = [.command, .shift]
        editMenu.addItem(NSMenuItem.separator())
        editMenu.addItem(withTitle: s.cut, action: #selector(NSText.cut(_:)), keyEquivalent: "x")
        editMenu.addItem(withTitle: s.copy, action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        editMenu.addItem(withTitle: s.paste, action: #selector(NSText.paste(_:)), keyEquivalent: "v")
        editMenu.addItem(withTitle: s.selectAll, action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        editMenuItem.submenu = editMenu

        let containerMenuItem = NSMenuItem()
        mainMenu.addItem(containerMenuItem)
        let containerMenu = NSMenu(title: s.containerMenu)
        let stopAllContainerItem = NSMenuItem(title: s.cleanContainersMenu, action: #selector(cleanAllContainersFromMenu(_:)), keyEquivalent: "k")
        stopAllContainerItem.keyEquivalentModifierMask = [.command, .option, .shift]
        stopAllContainerItem.target = self
        containerMenu.addItem(stopAllContainerItem)
        containerMenuItem.submenu = containerMenu

        let langMenuItem = NSMenuItem()
        mainMenu.addItem(langMenuItem)
        let langMenu = NSMenu(title: s.languageMenu)
        for loc in ShellLocale.allCases {
            let item = NSMenuItem(title: loc.displayLabel, action: #selector(selectLocaleFromMenu(_:)), keyEquivalent: "")
            item.target = self
            item.representedObject = loc.rawValue
            item.state = (loc == curLocale) ? .on : .off
            langMenu.addItem(item)
        }
        langMenuItem.submenu = langMenu

        let windowMenuItem = NSMenuItem()
        mainMenu.addItem(windowMenuItem)
        let windowMenu = NSMenu(title: s.windowMenu)
        let showWinItem = NSMenuItem(title: s.showMainWindow, action: #selector(showMainWindowFromMenu(_:)), keyEquivalent: "0")
        showWinItem.target = self
        windowMenu.addItem(showWinItem)
        windowMenu.addItem(withTitle: s.minimizeWindow, action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        windowMenu.addItem(withTitle: s.zoomWindow, action: #selector(NSWindow.performZoom(_:)), keyEquivalent: "")
        Self.parts.flatMap(\.windowMenuItems).forEach(windowMenu.addItem)
        windowMenuItem.submenu = windowMenu

        // macOS adds its search field to the Help menu.
        let helpMenuItem = NSMenuItem()
        mainMenu.addItem(helpMenuItem)
        let helpMenu = NSMenu(title: s.helpMenu)
        let helpItem = NSMenuItem(title: s.help, action: #selector(openHelpFromMenu(_:)), keyEquivalent: "?")
        helpItem.target = self
        helpMenu.addItem(helpItem)
        helpMenuItem.submenu = helpMenu

        NSApp.mainMenu = mainMenu
        NSApp.windowsMenu = windowMenu
        NSApp.helpMenu = helpMenu
    }

    private func rebuildStatusBarItem() {
        let s = ShellLocalization.strings()
        let curLocale = ShellLocalization.current

        let item = statusItem ?? NSStatusBar.system.statusItem(withLength: NSStatusItem.squareLength)
        statusItem = item
        if let button = item.button {
            let brand = ShellBranding.productName
            ShellBrandIcon.configureStatusBarButton(button, toolTip: brand)
        }

        let menu = NSMenu()
        if #available(macOS 14.0, *) {
            menu.addItem(NSMenuItem.sectionHeader(title: ShellBranding.productName))
        }
        let showItem = NSMenuItem(title: s.showMainWindow, action: #selector(showMainWindowFromMenu(_:)), keyEquivalent: "")
        showItem.target = self
        showItem.image = Self.menuSymbol("macwindow")
        menu.addItem(showItem)
        Self.parts.forEach { $0.languageChanged(to: curLocale.rawValue) }
        Self.parts.flatMap(\.statusMenuItems).forEach(menu.addItem)

        let openItem = NSMenuItem(title: s.openExeMenu, action: #selector(openExecutableFromMenu(_:)), keyEquivalent: "")
        openItem.target = self
        openItem.image = Self.menuSymbol("folder")
        menu.addItem(openItem)

        menu.addItem(NSMenuItem.separator())

        let cleanItem = NSMenuItem(title: s.cleanContainersMenu, action: #selector(cleanAllContainersFromMenu(_:)), keyEquivalent: "k")
        cleanItem.keyEquivalentModifierMask = [.command, .option, .shift]
        cleanItem.target = self
        cleanItem.image = Self.menuSymbol("stop.circle")
        let environments = NSMenuItem(title: s.containerMenu, action: nil, keyEquivalent: "")
        environments.image = Self.menuSymbol("macwindow.on.rectangle")
        let management = NSMenu(title: s.containerMenu)
        management.addItem(cleanItem)
        environments.submenu = management
        menu.addItem(environments)
        menu.addItem(NSMenuItem.separator())

        let langSubmenuItem = NSMenuItem(title: s.languageMenu, action: nil, keyEquivalent: "")
        langSubmenuItem.image = Self.menuSymbol("globe")
        let langSubmenu = NSMenu(title: s.languageMenu)
        for loc in ShellLocale.allCases {
            let locItem = NSMenuItem(title: loc.displayLabel, action: #selector(selectLocaleFromMenu(_:)), keyEquivalent: "")
            locItem.target = self
            locItem.representedObject = loc.rawValue
            locItem.state = (loc == curLocale) ? .on : .off
            langSubmenu.addItem(locItem)
        }
        langSubmenuItem.submenu = langSubmenu
        menu.addItem(langSubmenuItem)

        menu.addItem(NSMenuItem.separator())
        let quitItem = menu.addItem(withTitle: s.quitExevery, action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        quitItem.image = Self.menuSymbol("power")

        item.menu = menu
    }

    /// Small one-colour SF Symbol for the rows of the status-bar menu.
    public static func menuSymbol(_ name: String) -> NSImage? {
        guard let image = NSImage(systemSymbolName: name, accessibilityDescription: nil) else {
            return nil
        }
        let configured = image.withSymbolConfiguration(NSImage.SymbolConfiguration(pointSize: 13, weight: .regular)) ?? image
        configured.isTemplate = true
        return configured
    }

    public func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        guard sender.activationPolicy() == .accessory else { return true }
        showMainWindowFromMenu(nil)
        return false
    }

    @objc private func showMainWindowFromMenu(_ sender: Any?) {
        if NSApp.activationPolicy() == .accessory { NSApp.setActivationPolicy(.regular) }
        if window?.isMiniaturized == true { window?.deminiaturize(nil) }
        window?.makeKeyAndOrderFront(nil)
        if #available(macOS 14.0, *) {
            NSApp.activate()
        } else {
            NSApp.activate(ignoringOtherApps: true)
        }
    }

    /// Exevery's own window is in front and in use. An open file dialog or a game is not that.
    public var isInFront: Bool {
        NSApp.isActive && window?.isVisible == true && window?.isMiniaturized == false && window?.isKeyWindow == true
    }
    public func showWindow() { showMainWindowFromMenu(nil) }
    public func rebuildMenus() { rebuildMainMenu() }
    public func callPage(_ script: String, _ arguments: [String: Any]) async -> Any? {
        await viewController?.callPage(script, arguments)
    }
    public func markStatusItem(_ mark: String) {
        markStatusItem(mark, symbol: nil, description: nil)
    }

    public func markStatusItem(_ mark: String, symbol: String?, description: String?) {
        guard let item = statusItem, let button = item.button else { return }
        let label = NSMutableAttributedString(string: mark)
        if let symbol, let image = NSImage(systemSymbolName: symbol, accessibilityDescription: description) {
            let attachment = NSTextAttachment()
            attachment.image = image
            attachment.bounds = NSRect(x: 0, y: -2, width: 16, height: 16)
            label.append(NSAttributedString(attachment: attachment))
        }
        item.length = label.length == 0 ? NSStatusItem.squareLength : NSStatusItem.variableLength
        button.imagePosition = label.length == 0 ? .imageOnly : .imageLeading
        button.attributedTitle = label
        button.toolTip = [ShellBranding.productName, description].compactMap { $0 }.joined(separator: " · ")
    }

    @objc private func openHelpFromMenu(_ sender: Any?) {
        showMainWindowFromMenu(sender)
        (window?.contentViewController as? WebViewHostViewController)?.showHelp()
    }

    @objc private func openExecutableFromMenu(_ sender: Any?) {
        showMainWindowFromMenu(sender)
        let result = MacOpenPanelFileDialogProvider().selectPath(kind: .file)
        if !result.cancelled, let path = result.path, !path.isEmpty {
            shellHTTPListener?.notifyOpenFiles([path])
        }
    }

    @objc private func cleanAllContainersFromMenu(_ sender: Any?) {
        let s = ShellLocalization.strings()
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = String(s.cleanContainersMenu.dropLast())
        alert.informativeText = s.stopAllWarning
        alert.addButton(withTitle: s.cancelButton).keyEquivalent = "\u{1b}"
        alert.addButton(withTitle: alert.messageText).hasDestructiveAction = true
        NSApp.activate(ignoringOtherApps: true)
        guard alert.runModal() == .alertSecondButtonReturn else { return }
        handleEmergencyForceQuitHotKey()
    }

    private func handleEmergencyForceQuitHotKey() {
        if let listener=shellHTTPListener, !listener.shutdownAllRuntimeProcesses() {
            fputs("EXEVERY_APP_CLEANUP_UNRESOLVED monotonic=\(ProcessInfo.processInfo.systemUptime)\n",stderr)
        }
        window?.makeKeyAndOrderFront(nil)
        window?.orderFrontRegardless()
        NSApp.activate(ignoringOtherApps: true)
    }

    /// Registers ⌘⌥⇧Esc and ⌘⌥⇧K for the whole Mac, to stop a full-screen or stuck
    /// Windows program from anywhere. Carbon hot keys need no permission.
    private func registerEmergencyGlobalHotKeys() {
        guard emergencyHotKeyHandlerRef == nil else { return }
        var eventSpec = EventTypeSpec(
            eventClass: OSType(kEventClassKeyboard),
            eventKind: UInt32(kEventHotKeyPressed)
        )
        let callback: EventHandlerUPP = { _, eventRef, _ in
            guard let eventRef else { return OSStatus(eventNotHandledErr) }
            var hotKeyID = EventHotKeyID()
            let status = GetEventParameter(
                eventRef,
                EventParamName(kEventParamDirectObject),
                EventParamType(typeEventHotKeyID),
                nil,
                MemoryLayout<EventHotKeyID>.size,
                nil,
                &hotKeyID
            )
            guard status == noErr else { return status }
            // Carbon calls this on the main thread.
            if MainActor.assumeIsolated({ ExeveryMacShellApp.parts.contains { $0.hotKey(hotKeyID) } }) { return noErr }
            if hotKeyID.signature == ExeveryMacShellApp.keySignature, hotKeyID.id == DisplayOffer.keyID {
                Task { @MainActor in DisplayOffer.shared.take() }
                return noErr
            }
            if hotKeyID.signature == ExeveryMacShellApp.keySignature && (hotKeyID.id == 1 || hotKeyID.id == 2) {
                Task { @MainActor in
                    ExeveryMacShellApp.retainedDelegate?.handleEmergencyForceQuitHotKey()
                }
                return noErr
            }
            return OSStatus(eventNotHandledErr)
        }
        var handlerRef: EventHandlerRef?
        let installStatus = InstallEventHandler(
            GetApplicationEventTarget(),
            callback,
            1,
            &eventSpec,
            nil,
            &handlerRef
        )
        if installStatus == noErr {
            emergencyHotKeyHandlerRef = handlerRef
        }

        let modifiers = UInt32(cmdKey | optionKey | shiftKey)
        let escHotKeyID = EventHotKeyID(signature: Self.keySignature, id: 1)
        var escRef: EventHotKeyRef?
        if RegisterEventHotKey(
            UInt32(kVK_Escape),
            modifiers,
            escHotKeyID,
            GetApplicationEventTarget(),
            0,
            &escRef
        ) == noErr {
            emergencyEscapeHotKeyRef = escRef
        }

        let kHotKeyID = EventHotKeyID(signature: Self.keySignature, id: 2)
        var kRef: EventHotKeyRef?
        if RegisterEventHotKey(
            UInt32(kVK_ANSI_K),
            modifiers,
            kHotKeyID,
            GetApplicationEventTarget(),
            0,
            &kRef
        ) == noErr {
            emergencyKHotKeyRef = kRef
        }
    }

    @objc private func openOpenSourceNoticesFromMenu(_ sender: Any?) {
        let noticesURL = ShellRuntimePaths.openSourceNoticesURL(
            packageDirectory: ShellRuntimePaths.packageDirectory()
        )
        if FileManager.default.fileExists(atPath: noticesURL.path) {
            NSWorkspace.shared.open(noticesURL)
        } else {
            showMainWindowFromMenu(sender)
        }
    }

    @objc private func selectLocaleFromMenu(_ sender: NSMenuItem) {
        guard let raw = sender.representedObject as? String,
              let loc = ShellLocale(rawValue: raw)
        else {
            return
        }
        ShellLocalization.current = loc
        rebuildMainMenu()
        rebuildStatusBarItem()
        registerEmergencyGlobalHotKeys()
        viewController?.setWebLocale(loc)
    }

    public func application(_ application: NSApplication, open urls: [URL]) {
        // A launcher link goes to the Windows launcher, not to this window:
        // the user is mid sign-in in their browser and the launcher's own
        // window is where it continues.
        for link in urls.map(\.absoluteString) where ShellLauncherLinks.scheme(of: link) != nil {
            if let listener = shellHTTPListener {
                listener.openLauncherLink(link)
            } else {
                earlyLauncherLinks.append(link)
            }
        }
        let paths = urls.filter(\.isFileURL).map(\.path)
        guard !paths.isEmpty else { return }
        if NSApp.activationPolicy() == .accessory { NSApp.setActivationPolicy(.regular) }
        if let listener = shellHTTPListener {
            listener.notifyOpenFiles(paths)
        } else {
            earlyOpenFilePaths.append(contentsOf: paths)
        }
        window?.makeKeyAndOrderFront(nil)
        if #available(macOS 14.0, *) {
            NSApp.activate()
        } else {
            NSApp.activate(ignoringOtherApps: true)
        }
    }

    public func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    public func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        guard ShellHTTPBridge.allowTerminationDuringStorageMaintenance() else { return .terminateCancel }
        // Each may still have something to finish; the last one lets the app go.
        var waiting = 0
        for part in Self.parts where part.finishBeforeQuit({
            waiting -= 1
            if waiting == 0 { sender.reply(toApplicationShouldTerminate: true) }
        }) { waiting += 1 }
        return waiting > 0 ? .terminateLater : .terminateNow
    }

    public func applicationWillTerminate(_ notification: Notification) {
        if let listener=shellHTTPListener, !listener.shutdownAllRuntimeProcesses() {
            fputs("EXEVERY_APP_CLEANUP_UNRESOLVED monotonic=\(ProcessInfo.processInfo.systemUptime)\n",stderr)
        }
        shellHTTPListener?.closeOpenedLibraryImages()
        shellHTTPListener?.stop()
        if let dataDirectory = Self.bridgeDiscoveryDataDirectory {
            ShellBridgeDiscovery.remove(dataDirectory: dataDirectory)
        }
    }

    private static func applyApplicationIcon() {
        NSApplication.shared.applicationIconImage = ShellBrandIcon.loadOrMakeAppIcon()
    }

    private static var bridgeDiscoveryDataDirectory: String?

    private static func startShellHTTPBridge(packageDirectory: URL) -> ShellHTTPBridgeStartup {
        let environment = ProcessInfo.processInfo.environment
        let token = environment["EXEVERY_BRIDGE_TOKEN"]
            .flatMap { value -> BridgeToken? in
                let trimmed = value.trimmingCharacters(in: .whitespacesAndNewlines)
                return trimmed.isEmpty ? nil : BridgeToken(rawValue: trimmed)
            }
            ?? BridgeToken.generate()
        let requestedPort = environment["EXEVERY_BRIDGE_PORT"]
            .flatMap { UInt16($0.trimmingCharacters(in: .whitespacesAndNewlines)) }
            ?? 0
        do {
            let context = ShellRuntimePaths.defaultBridgeContext(packageDirectory: packageDirectory)
            var executorEnv: [String: String] = [:]
            if let metalRunner = context.metalRunnerPath, !metalRunner.isEmpty {
                executorEnv["EXEVERY_METAL_RUNNER_BIN"] = metalRunner
            }
            if let metalRtDir = context.metalRuntimeDirectory, !metalRtDir.isEmpty {
                executorEnv["EXEVERY_METAL_RUNTIME_DIR"] = metalRtDir
            }
            for feature in features {
                executorEnv.merge(feature.coreEnvironment) { $1 }
            }
            let plan = ShellHTTPBridgeLaunchPlan(
                listenerConfig: try ShellHTTPListenerConfig(bindHost: "127.0.0.1", port: requestedPort),
                token: token,
                context: context
            )
            let executor = ExeveryCoreProcessExecutor(
                executableURL: ShellRuntimePaths.exeveryCoreExecutableURL(packageDirectory: packageDirectory),
                environmentOverrides: executorEnv,
                runtimeCacheDirectory: context.runtimeCacheDirectory
            )
            parts.forEach { $0.coreReady(executor, dataDirectory: context.dataDirectory) }
            let listener = try ShellHTTPListener(
                listenerConfig: plan.listenerConfig,
                token: plan.token,
                context: plan.context,
                executor: executor,
                fileDialogProvider: MacOpenPanelFileDialogProvider(),
                features: features
            )
            try listener.start()
            listener.prefetchDotnetBase()
            listener.removeCompanionFiles()
            listener.startFeatures()
            // Lets Mac shortcuts reach this app instead of running core alone.
            do {
                try ShellBridgeDiscovery.write(
                    dataDirectory: context.dataDirectory,
                    port: listener.boundPort,
                    token: plan.token.rawValue
                )
                bridgeDiscoveryDataDirectory = context.dataDirectory
            } catch {
                NSLog("ExeveryMacShell could not write shortcut bridge discovery: \(String(describing: error))")
            }
            return ShellHTTPBridgeStartup(
                token: plan.token,
                listener: listener,
                webUIBridgeLaunchConfig: try plan.webUIBridgeLaunchConfig(boundPort: listener.boundPort)
            )
        } catch {
            NSLog("ExeveryMacShell shell-http bridge startup disabled after error: \(String(describing: error))")
            return ShellHTTPBridgeStartup(token: token, listener: nil, webUIBridgeLaunchConfig: nil)
        }
    }

    public func windowDidUpdate(_ notification: Notification) {
        (notification.object as? MainWindow)?.alignWindowControls()
    }

    public func windowDidResize(_ notification: Notification) {
        (notification.object as? MainWindow)?.alignWindowControls()
        persistIsolatedMainWindowFrameIfNeeded()
    }

    public func windowDidMove(_ notification: Notification) {
        persistIsolatedMainWindowFrameIfNeeded()
    }

    public func windowWillClose(_ notification: Notification) {
        persistIsolatedMainWindowFrameIfNeeded()
    }

    private func persistIsolatedMainWindowFrameIfNeeded() {
        // The frame in full screen is not the window's own.
        guard let window, let prefs = isolatedWindowFramePrefs, !window.styleMask.contains(.fullScreen), window.styleMask.contains(.titled) else { return }
        prefs.set(NSStringFromRect(window.frame), forKey: ShellPreferenceStore.mainWindowFrameKey)
    }
}

struct ShellHTTPBridgeStartup {
    let token: BridgeToken
    let listener: ShellHTTPListener?
    let webUIBridgeLaunchConfig: WebUIBridgeLaunchConfig?
}
