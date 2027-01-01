import type { CanonicalLocale } from './types';
import { EXACT_PHRASES, lookupExactPhrase } from './phrases';

export type Pattern = (trimmed: string, locale: CanonicalLocale) => string | null;
const more: Pattern[] = [];
/** Sentences with a number or a name in them that are not part of this app. */
export const registerPattern = (pattern: Pattern): void => void more.push(pattern);

export function translateDynamicPattern(trimmed: string, locale: CanonicalLocale): string | null {
  // Messages that keep a name, drive letter or size.
  const PRESERVING_PATTERNS: Array<[RegExp, Partial<Record<CanonicalLocale, string>>]> = [
    // Answers to an action, and rare states.
    [/^활성화된 기기가 없습니다 \(0 \/ (\d+)\)$/, {"en": "No active devices (0 / $1)", "ja": "認証されたデバイスはありません (0 / $1)", "zh-Hans": "暂无已激活设备 (0 / $1)", "zh-Hant": "尚無已啟用裝置 (0 / $1)", "de": "Keine aktiven Geräte (0 / $1)", "fr": "Aucun appareil actif (0 / $1)", "es": "Sin dispositivos activos (0 / $1)", "pt-BR": "Nenhum dispositivo ativo (0 / $1)", "ru": "Нет активных устройств (0 / $1)"}],
    [/^Sanitized \((\d+) files\)$/, {"en": "$1 files, personal details removed", "ko": "개인 정보를 지운 파일 $1개", "ja": "個人情報を除いたファイル $1 個", "zh-Hans": "$1 个文件，已移除个人信息", "zh-Hant": "$1 個檔案，已移除個人資訊", "de": "$1 Dateien ohne persönliche Angaben", "fr": "$1 fichiers, sans données personnelles", "es": "$1 archivos sin datos personales", "pt-BR": "$1 arquivos sem dados pessoais", "ru": "Файлов: $1, личные данные удалены"}],
    [/^Installer set: (.+)$/, {"en": "Installer set: $1", "ko": "설치 파일을 지정했습니다: $1", "ja": "インストーラーを設定しました: $1", "zh-Hans": "已设置安装程序: $1", "zh-Hant": "已設定安裝程式: $1", "de": "Installationsprogramm festgelegt: $1", "fr": "Installateur choisi : $1", "es": "Instalador elegido: $1", "pt-BR": "Instalador definido: $1", "ru": "Установщик выбран: $1"}],
    [/^Created env (.+)\.$/, {"en": "Environment “$1” created.", "ko": "환경 “$1”을(를) 만들었습니다.", "ja": "環境「$1」を作成しました。", "zh-Hans": "已创建环境“$1”。", "zh-Hant": "已建立環境「$1」。", "de": "Umgebung „$1“ erstellt.", "fr": "Environnement « $1 » créé.", "es": "Se creó el entorno «$1».", "pt-BR": "Ambiente “$1” criado.", "ru": "Среда «$1» создана."}],
    [/^Creating env (.+)…$/, {"en": "Creating environment “$1”…", "ko": "환경 “$1” 만드는 중…", "ja": "環境「$1」を作成しています…", "zh-Hans": "正在创建环境“$1”…", "zh-Hant": "正在建立環境「$1」…", "de": "Umgebung „$1“ wird erstellt …", "fr": "Création de l’environnement « $1 »…", "es": "Creando el entorno «$1»…", "pt-BR": "Criando o ambiente “$1”…", "ru": "Создаётся среда «$1»…"}],
    [/^Deleted env (.+)\.$/, {"en": "Environment “$1” deleted.", "ko": "환경 “$1”을(를) 삭제했습니다.", "ja": "環境「$1」を削除しました。", "zh-Hans": "已删除环境“$1”。", "zh-Hant": "已刪除環境「$1」。", "de": "Umgebung „$1“ gelöscht.", "fr": "Environnement « $1 » supprimé.", "es": "Se eliminó el entorno «$1».", "pt-BR": "Ambiente “$1” apagado.", "ru": "Среда «$1» удалена."}],
    [/^Deleting env (.+)…$/, {"en": "Deleting environment “$1”…", "ko": "환경 “$1” 삭제하는 중…", "ja": "環境「$1」を削除しています…", "zh-Hans": "正在删除环境“$1”…", "zh-Hant": "正在刪除環境「$1」…", "de": "Umgebung „$1“ wird gelöscht …", "fr": "Suppression de l’environnement « $1 »…", "es": "Eliminando el entorno «$1»…", "pt-BR": "Apagando o ambiente “$1”…", "ru": "Удаляется среда «$1»…"}],
    [/^Delete env "(.+)"\? This removes the overlay directory\.$/, {"en": "Delete environment “$1”? Its folder is removed too.", "ko": "환경 “$1”을(를) 삭제할까요? 환경 폴더도 함께 삭제됩니다.", "ja": "環境「$1」を削除しますか？そのフォルダも削除されます。", "zh-Hans": "要删除环境“$1”吗？其文件夹也会一并删除。", "zh-Hant": "要刪除環境「$1」嗎？其檔案夾也會一併刪除。", "de": "Umgebung „$1“ löschen? Ihr Ordner wird ebenfalls gelöscht.", "fr": "Supprimer l’environnement « $1 » ? Son dossier sera aussi supprimé.", "es": "¿Eliminar el entorno «$1»? También se eliminará su carpeta.", "pt-BR": "Apagar o ambiente “$1”? A pasta dele também será apagada.", "ru": "Удалить среду «$1»? Её папка тоже будет удалена."}],
    [/^(.+) GiB · over by (.+) GiB$/, {"en": "$1 GiB · over by $2 GiB", "ko": "$1 GiB · $2 GiB 초과", "ja": "$1 GiB · $2 GiB 超過", "zh-Hans": "$1 GiB · 超出 $2 GiB", "zh-Hant": "$1 GiB · 超出 $2 GiB", "de": "$1 GiB · $2 GiB darüber", "fr": "$1 Gio · dépassée de $2 Gio", "es": "$1 GiB · $2 GiB de más", "pt-BR": "$1 GiB · $2 GiB a mais", "ru": "$1 ГиБ · превышение $2 ГиБ"}],
    [/^Shared folder set to (.+)$/, {"en": "Shared folder set to $1", "ko": "공유 폴더를 바꿨습니다: $1", "ja": "共有フォルダを変更しました: $1", "zh-Hans": "共享文件夹已设为 $1", "zh-Hant": "共用檔案夾已設為 $1", "de": "Geteilter Ordner: $1", "fr": "Dossier partagé : $1", "es": "Carpeta compartida: $1", "pt-BR": "Pasta compartilhada: $1", "ru": "Общая папка: $1"}],
    [/^Storage limit set to (\d+) GB\.$/, {"en": "Storage limit set to $1 GB.", "ko": "저장 공간 한도를 $1 GB로 정했습니다.", "ja": "ストレージの上限を $1 GB にしました。", "zh-Hans": "储存空间上限已设为 $1 GB。", "zh-Hant": "儲存空間上限已設為 $1 GB。", "de": "Speicherlimit auf $1 GB gesetzt.", "fr": "Limite de stockage fixée à $1 Go.", "es": "Límite de almacenamiento: $1 GB.", "pt-BR": "Limite de armazenamento: $1 GB.", "ru": "Лимит хранилища: $1 ГБ."}],
    [/^The app reported an error \(code (.+)\)\.$/, {"en": "The app reported an error (code $1).", "ko": "앱에서 오류가 발생했습니다(코드 $1).", "ja": "アプリでエラーが発生しました（コード $1）。", "zh-Hans": "App 报告了错误（代码 $1）。", "zh-Hant": "App 回報了錯誤（代碼 $1）。", "de": "Die App hat einen Fehler gemeldet (Code $1).", "fr": "L’app a signalé une erreur (code $1).", "es": "La app informó de un error (código $1).", "pt-BR": "O app informou um erro (código $1).", "ru": "Приложение сообщило об ошибке (код $1)."}],
    [/^Unable to load (.+) state\. Open diagnostics for details\.$/, {"en": "$1 could not start. The details are below.", "ko": "$1를 시작하지 못했습니다. 자세한 내용은 아래에 있습니다.", "ja": "$1 を開始できませんでした。詳細は下にあります。", "zh-Hans": "$1 无法启动。详情见下方。", "zh-Hant": "$1 無法啟動。詳情見下方。", "de": "$1 konnte nicht starten. Details stehen unten.", "fr": "$1 n’a pas pu démarrer. Les détails sont ci-dessous.", "es": "$1 no pudo iniciarse. Los detalles están abajo.", "pt-BR": "O $1 não pôde iniciar. Os detalhes estão abaixo.", "ru": "Не удалось запустить $1. Подробности ниже."}],
    [/^Install failed at "(.+)"\.$/, {"en": "Install failed at “$1”.", "ko": "설치하지 못했습니다(단계: $1).", "ja": "インストールできませんでした（段階: $1）。", "zh-Hans": "安装失败（步骤: $1）。", "zh-Hant": "安裝失敗（步驟: $1）。", "de": "Installation fehlgeschlagen (Schritt: $1).", "fr": "L’installation a échoué (étape : $1).", "es": "La instalación falló (paso: $1).", "pt-BR": "A instalação falhou (etapa: $1).", "ru": "Не удалось установить (этап: $1)."}],
    // Shell and core messages that carry a volume, path or bundle name.
    [/^Failed to create diagnostics bundle directory: (.+)$/, {"en": "Failed to create diagnostics bundle directory: $1", "ko": "진단 파일 폴더를 만들지 못했습니다: $1", "ja": "診断ファイルのフォルダを作成できませんでした: $1", "zh-Hans": "无法创建诊断文件的文件夹: $1", "zh-Hant": "無法建立診斷檔案的資料夾: $1", "de": "Der Ordner für die Diagnosedatei konnte nicht erstellt werden: $1", "fr": "Impossible de créer le dossier du fichier de diagnostic : $1", "es": "No se pudo crear la carpeta del archivo de diagnóstico: $1", "pt-BR": "Não foi possível criar a pasta do arquivo de diagnóstico: $1", "ru": "Не удалось создать папку для файла диагностики: $1"}],
    [/^The specified file does not exist: (.+)$/, {"en": "The specified file does not exist: $1", "ko": "파일을 찾을 수 없습니다: $1", "ja": "ファイルが見つかりません: $1", "zh-Hans": "找不到文件: $1", "zh-Hant": "找不到檔案: $1", "de": "Die Datei wurde nicht gefunden: $1", "fr": "Fichier introuvable : $1", "es": "No se encontró el archivo: $1", "pt-BR": "Arquivo não encontrado: $1", "ru": "Файл не найден: $1"}],
    [/^The specified executable does not exist: (.+)$/, {"en": "The specified executable does not exist: $1", "ko": "실행 파일을 찾을 수 없습니다: $1", "ja": "実行ファイルが見つかりません: $1", "zh-Hans": "找不到可执行文件: $1", "zh-Hant": "找不到執行檔: $1", "de": "Die Programmdatei wurde nicht gefunden: $1", "fr": "Exécutable introuvable : $1", "es": "No se encontró el ejecutable: $1", "pt-BR": "Executável não encontrado: $1", "ru": "Исполняемый файл не найден: $1"}],
    [/^(.+) has not made its sign-in certificate yet\. Install it and sign in once\.$/, {"en": "$1 has not made its sign-in certificate yet. Install it and sign in once.", "ko": "$1의 로그인 인증서가 아직 없습니다. 설치한 뒤 한 번 로그인하세요.", "ja": "$1 のサインイン証明書がまだありません。インストールして一度サインインしてください。", "zh-Hans": "$1 尚未生成登录证书。请安装并登录一次。", "zh-Hant": "$1 尚未產生登入憑證。請安裝並登入一次。", "de": "$1 hat noch kein Anmeldezertifikat erstellt. Installiere den Launcher und melde dich einmal an.", "fr": "$1 n’a pas encore créé son certificat de connexion. Installez-le et connectez-vous une fois.", "es": "$1 aún no ha creado su certificado de inicio de sesión. Instálalo e inicia sesión una vez.", "pt-BR": "O $1 ainda não criou seu certificado de login. Instale-o e faça login uma vez.", "ru": "$1 ещё не создал сертификат входа. Установите его и войдите один раз."}],
    [/^macOS did not trust (.+)'s certificate\.$/, {"en": "macOS did not trust $1's certificate.", "ko": "macOS에서 $1 인증서를 신뢰하도록 설정하지 못했습니다.", "ja": "macOS で $1 の証明書を信頼できませんでした。", "zh-Hans": "macOS 未信任 $1 的证书。", "zh-Hant": "macOS 未信任 $1 的憑證。", "de": "macOS hat dem Zertifikat von $1 nicht vertraut.", "fr": "macOS n’a pas approuvé le certificat de $1.", "es": "macOS no ha confiado en el certificado de $1.", "pt-BR": "O macOS não confiou no certificado do $1.", "ru": "macOS не доверяет сертификату $1."}],
    [/^Close apps and files using (.+), then try again\.$/, {"en": "Close apps and files using $1, then try again.", "ko": "$1을(를) 사용 중인 앱과 파일을 닫은 뒤 다시 시도하세요.", "ja": "$1 を使用しているアプリとファイルを閉じてから、もう一度お試しください。", "zh-Hans": "请关闭正在使用 $1 的应用和文件，然后重试。", "zh-Hant": "請關閉正在使用 $1 的應用程式與檔案，然後再試一次。", "de": "Schließe Apps und Dateien, die $1 verwenden, und versuche es erneut.", "fr": "Fermez les apps et fichiers qui utilisent $1, puis réessayez.", "es": "Cierra las apps y los archivos que usan $1 y vuelve a intentarlo.", "pt-BR": "Feche os apps e arquivos que usam $1 e tente novamente.", "ru": "Закройте приложения и файлы, использующие $1, и повторите попытку."}],
    [/^Could not disconnect (.+)\. Close apps or files using it and try again\.$/, {"en": "Could not disconnect $1. Close apps or files using it and try again.", "ko": "$1 연결을 해제하지 못했습니다. 사용 중인 앱이나 파일을 닫은 뒤 다시 시도하세요.", "ja": "$1 の接続を解除できませんでした。使用中のアプリやファイルを閉じてから、もう一度お試しください。", "zh-Hans": "无法断开 $1。请关闭正在使用它的应用或文件，然后重试。", "zh-Hant": "無法中斷 $1。請關閉正在使用它的應用程式或檔案，然後再試一次。", "de": "$1 konnte nicht getrennt werden. Schließe Apps oder Dateien, die es verwenden, und versuche es erneut.", "fr": "Impossible de déconnecter $1. Fermez les apps ou fichiers qui l’utilisent, puis réessayez.", "es": "No se pudo desconectar $1. Cierra las apps o los archivos que lo usan y vuelve a intentarlo.", "pt-BR": "Não foi possível desconectar $1. Feche os apps ou arquivos que o usam e tente novamente.", "ru": "Не удалось отключить $1. Закройте использующие его приложения или файлы и повторите попытку."}],
    [/^No Windows app registered (.+): links\.$/, {"en": "No Windows app registered $1: links.", "ko": "$1: 링크를 등록한 Windows 앱이 없습니다.", "ja": "$1: リンクを登録した Windows アプリはありません。", "zh-Hans": "没有 Windows 应用注册 $1: 链接。", "zh-Hant": "沒有 Windows 應用程式註冊 $1: 連結。", "de": "Keine Windows-App hat $1:-Links registriert.", "fr": "Aucune app Windows n’a enregistré les liens $1:.", "es": "Ninguna app de Windows registró enlaces $1:.", "pt-BR": "Nenhum app do Windows registrou links $1:.", "ru": "Ни одно приложение Windows не зарегистрировало ссылки $1:."}],
    [/^macOS did not make (?:this )?Exevery (?:profile )?the app for (.+): links\.$/, {"en": "macOS did not make Exevery the app for $1: links.", "ko": "macOS에서 $1: 링크를 여는 앱을 Exevery로 바꾸지 못했습니다.", "ja": "macOS で $1: リンクを開くアプリを Exevery に変更できませんでした。", "zh-Hans": "macOS 未将 Exevery 设为打开 $1: 链接的应用。", "zh-Hant": "macOS 未將 Exevery 設為開啟 $1: 連結的應用程式。", "de": "macOS hat Exevery nicht als App für $1:-Links festgelegt.", "fr": "macOS n’a pas défini Exevery comme app pour les liens $1:.", "es": "macOS no estableció Exevery como la app para los enlaces $1:.", "pt-BR": "O macOS não definiu o Exevery como o app para links $1:.", "ru": "macOS не назначила Exevery приложением для ссылок $1:."}],
    [/^The external drive \(\/Volumes\/(.+)\) is not connected\. Connect it and try again\.$/, {"ko": "외장 드라이브(/Volumes/$1)가 연결되어 있지 않습니다. 외장 드라이브를 연결한 뒤 다시 실행해 주세요.", "ja": "外部ドライブ (/Volumes/$1) が接続されていません。接続してからもう一度お試しください。", "zh-Hans": "外置驱动器 (/Volumes/$1) 未连接。请连接后重试。", "zh-Hant": "外接磁碟 (/Volumes/$1) 未連接。請連接後再試一次。", "de": "Das externe Laufwerk (/Volumes/$1) ist nicht verbunden. Verbinden Sie es und versuchen Sie es erneut.", "fr": "Le disque externe (/Volumes/$1) n’est pas connecté. Connectez-le puis réessayez.", "es": "La unidad externa (/Volumes/$1) no está conectada. Conéctala y vuelve a intentarlo.", "pt-BR": "A unidade externa (/Volumes/$1) não está conectada. Conecte-a e tente novamente.", "ru": "Внешний диск (/Volumes/$1) не подключён. Подключите его и повторите попытку."}],
    [/^The external drive is not connected: (.+)$/, {"ko": "외장 드라이브가 연결되어 있지 않습니다: $1", "ja": "外付けドライブが接続されていません: $1", "zh-Hans": "外置驱动器未连接: $1", "zh-Hant": "外接磁碟未連接: $1", "de": "Das externe Laufwerk ist nicht verbunden: $1", "fr": "Le disque externe n’est pas connecté : $1", "es": "La unidad externa no está conectada: $1", "pt-BR": "A unidade externa não está conectada: $1", "ru": "Внешний диск не подключён: $1"}],
    [/^External drive path not found: (.+)$/, {"ko": "외장 드라이브 경로를 찾을 수 없습니다: $1", "ja": "外部ドライブのパスが見つかりません: $1", "zh-Hans": "找不到外置驱动器路径: $1", "zh-Hant": "找不到外接磁碟路徑: $1", "de": "Pfad des externen Laufwerks nicht gefunden: $1", "fr": "Chemin du disque externe introuvable : $1", "es": "No se encontró la ruta de la unidad externa: $1", "pt-BR": "Caminho da unidade externa não encontrado: $1", "ru": "Путь к внешнему диску не найден: $1"}],
    [/^Created a shortcut in the macOS Applications folder \(~\/Applications\/(.+)\)\.$/, {"ko": "macOS 응용 프로그램 폴더(~/Applications/$1)에 바로가기를 생성했습니다.", "ja": "macOS のアプリケーションフォルダ (~/Applications/$1) にショートカットを作成しました。", "zh-Hans": "已在 macOS 应用程序文件夹 (~/Applications/$1) 中创建快捷方式。", "zh-Hant": "已在 macOS 應用程式資料夾 (~/Applications/$1) 中建立捷徑。", "de": "Verknüpfung im macOS-Programme-Ordner (~/Applications/$1) erstellt.", "fr": "Raccourci créé dans le dossier Applications de macOS (~/Applications/$1).", "es": "Se creó un acceso directo en la carpeta Aplicaciones de macOS (~/Applications/$1).", "pt-BR": "Atalho criado na pasta Aplicativos do macOS (~/Applications/$1).", "ru": "Ярлык создан в папке «Программы» macOS (~/Applications/$1)."}],
    [/^셰이더 캐시를 비웠습니다 \((.+)\)\.$/, {"en": "Shader cache cleared ($1).", "ja": "シェーダーキャッシュを消去しました ($1)。", "zh-Hans": "已清除着色器缓存（$1）。", "zh-Hant": "已清除著色器快取（$1）。", "de": "Shader-Cache geleert ($1).", "fr": "Cache des shaders vidé ($1).", "es": "Caché de sombreadores vaciada ($1).", "pt-BR": "Cache de shaders limpo ($1).", "ru": "Кэш шейдеров очищен ($1)."}],
    [/^프레임 생성을 (\d)배로 켰습니다\.$/, {"en": "Frame generation on at $1x.", "ja": "フレーム生成を $1 倍でオンにしました。", "zh-Hans": "已开启 $1 倍帧生成。", "zh-Hant": "已開啟 $1 倍影格生成。", "de": "Bildgenerierung mit $1x eingeschaltet.", "fr": "Génération d’images activée en $1x.", "es": "Generación de fotogramas activada a $1x.", "pt-BR": "Geração de quadros ativada em $1x.", "ru": "Генерация кадров включена: $1x."}],
    [/^(\d)배$/, {"en": "$1x", "ja": "$1 倍", "zh-Hans": "$1 倍", "zh-Hant": "$1 倍", "de": "$1x", "fr": "$1x", "es": "$1x", "pt-BR": "$1x", "ru": "$1x"}],
    [/^프레임을 (\d+) FPS로 제한합니다\.$/, {"en": "Frame rate capped at $1 FPS.", "ja": "フレームレートを $1 FPS に制限します。", "zh-Hans": "帧率已限制为 $1 FPS。", "zh-Hant": "影格率已限制為 $1 FPS。", "de": "Bildrate auf $1 FPS begrenzt.", "fr": "Fréquence d’images limitée à $1 FPS.", "es": "Velocidad de fotogramas limitada a $1 FPS.", "pt-BR": "Taxa de quadros limitada a $1 FPS.", "ru": "Частота кадров ограничена до $1 FPS."}],
    [/^(.+) 시작 중$/, {"en": "$1 starting", "ja": "$1 起動中", "zh-Hans": "$1 启动中", "zh-Hant": "$1 啟動中", "de": "$1 startet", "fr": "$1 démarrage", "es": "$1 iniciando", "pt-BR": "$1 iniciando", "ru": "$1 запускается"}],
    [/^(.+) 실행 중$/, {"en": "$1 running", "ja": "$1 実行中", "zh-Hans": "$1 运行中", "zh-Hant": "$1 執行中", "de": "$1 läuft", "fr": "$1 en cours", "es": "$1 en ejecución", "pt-BR": "$1 em execução", "ru": "$1 работает"}],
    [/^여유 (.+) \/ 전체 (.+)$/, {"en": "$1 free of $2", "ja": "空き $1 / 全体 $2", "zh-Hans": "可用 $1 / 共 $2", "zh-Hant": "可用 $1 / 共 $2", "de": "$1 frei von $2", "fr": "$1 libres sur $2", "es": "$1 libres de $2", "pt-BR": "$1 livres de $2", "ru": "Свободно $1 из $2"}],
    [/^(.+) \(([A-Z]):\\\) 외장 드라이브가 연결되었습니다\.$/, {"en": "Connected $1 as $2:.", "ja": "$1 を $2: として接続しました。", "zh-Hans": "已将 $1 连接为 $2:。", "zh-Hant": "已將 $1 連接為 $2:。", "de": "$1 als $2: verbunden.", "fr": "$1 connecté comme $2:.", "es": "$1 conectado como $2:.", "pt-BR": "$1 conectado como $2:.", "ru": "$1 подключён как $2:."}],
    [/^([A-Z]:?)\\? 외장 드라이브 연결이 해제되었습니다\.$/, {"en": "Disconnected external drive $1.", "ja": "外付けドライブ $1 の接続を解除しました。", "zh-Hans": "已断开外置驱动器 $1。", "zh-Hant": "已中斷外接磁碟機 $1。", "de": "Externes Laufwerk $1 getrennt.", "fr": "Disque externe $1 déconnecté.", "es": "Unidad externa $1 desconectada.", "pt-BR": "Unidade externa $1 desconectada.", "ru": "Внешний диск $1 отключён."}],
    [/^([A-Z]): 드라이브가 (.+)에 연결되었습니다\.$/, {"en": "Drive $1: connected to $2.", "ja": "ドライブ $1: を $2 に接続しました。", "zh-Hans": "驱动器 $1: 已连接到 $2。", "zh-Hant": "磁碟機 $1: 已連接到 $2。", "de": "Laufwerk $1: mit $2 verbunden.", "fr": "Lecteur $1: connecté à $2.", "es": "Unidad $1: conectada a $2.", "pt-BR": "Unidade $1: conectada a $2.", "ru": "Диск $1: подключён к $2."}],
    [/^([A-Z]): 드라이브 연결이 해제되었습니다\.$/, {"en": "Drive $1: disconnected.", "ja": "ドライブ $1: の接続を解除しました。", "zh-Hans": "驱动器 $1: 已断开。", "zh-Hant": "磁碟機 $1: 已中斷。", "de": "Laufwerk $1: getrennt.", "fr": "Lecteur $1: déconnecté.", "es": "Unidad $1: desconectada.", "pt-BR": "Unidade $1: desconectada.", "ru": "Диск $1: отключён."}],
    [/^(.+) Mac 바로가기가 생성되었습니다\.$/, {"en": "Created a Mac shortcut for $1.", "ja": "$1 の Mac ショートカットを作成しました。", "zh-Hans": "已为 $1 创建 Mac 快捷方式。", "zh-Hant": "已為 $1 建立 Mac 捷徑。", "de": "Mac-Verknüpfung für $1 erstellt.", "fr": "Raccourci Mac créé pour $1.", "es": "Acceso directo de Mac creado para $1.", "pt-BR": "Atalho do Mac criado para $1.", "ru": "Ярлык Mac для $1 создан."}],
    [/^지금은 (.+)에서 엽니다$/, {"en": "$1 opens these now", "ja": "現在は $1 で開きます", "zh-Hans": "目前由 $1 打开", "zh-Hant": "目前由 $1 開啟", "de": "Derzeit öffnet $1 diese", "fr": "$1 les ouvre actuellement", "es": "Ahora los abre $1", "pt-BR": "Agora o $1 abre", "ru": "Сейчас открывает $1"}],
    [/^(.+): 링크를 넘겼습니다\.$/, {"en": "$1: sent the link.", "ja": "$1: リンクを渡しました。", "zh-Hans": "$1: 已传递链接。", "zh-Hant": "$1: 已傳遞連結。", "de": "$1: Link übergeben.", "fr": "$1 : lien transmis.", "es": "$1: enlace enviado.", "pt-BR": "$1: link enviado.", "ru": "$1: ссылка передана."}],
    [/^(.+): 실행하는 중입니다\. 준비되면 링크를 넘깁니다\.$/, {"en": "$1: starting. The link goes over once it is ready.", "ja": "$1: 起動中です。準備ができたらリンクを渡します。", "zh-Hans": "$1: 正在启动。准备好后传递链接。", "zh-Hant": "$1: 正在啟動。準備好後傳遞連結。", "de": "$1: wird gestartet. Der Link folgt, sobald es bereit ist.", "fr": "$1 : démarrage. Le lien sera transmis dès qu’il sera prêt.", "es": "$1: iniciando. El enlace se enviará cuando esté listo.", "pt-BR": "$1: iniciando. O link será enviado quando estiver pronto.", "ru": "$1: запуск. Ссылка будет передана, когда он будет готов."}],
    [/^(.+): 이 링크를 받을 Windows 앱이 설치되어 있지 않습니다\.$/, {"en": "$1: no Windows app here takes this link.", "ja": "$1: このリンクを受け取る Windows アプリがインストールされていません。", "zh-Hans": "$1: 没有安装可接收此链接的 Windows 应用。", "zh-Hant": "$1: 沒有安裝可接收此連結的 Windows 應用程式。", "de": "$1: Keine installierte Windows-App nimmt diesen Link an.", "fr": "$1 : aucune app Windows installée ne prend ce lien.", "es": "$1: no hay ninguna app de Windows instalada que reciba este enlace.", "pt-BR": "$1: nenhum app do Windows instalado recebe este link.", "ru": "$1: не установлено приложение Windows, которое примет эту ссылку."}],
    [/^(.+): 링크를 넘기지 못했습니다\.$/, {"en": "$1: could not send the link.", "ja": "$1: リンクを渡せませんでした。", "zh-Hans": "$1: 无法传递链接。", "zh-Hant": "$1: 無法傳遞連結。", "de": "$1: Link konnte nicht übergeben werden.", "fr": "$1 : impossible de transmettre le lien.", "es": "$1: no se pudo enviar el enlace.", "pt-BR": "$1: não foi possível enviar o link.", "ru": "$1: не удалось передать ссылку."}],
  ];
  for (const [rx, outs] of PRESERVING_PATTERNS) {
    const m = rx.exec(trimmed);
    if (!m) continue;
    const template = outs[locale];
    if (locale === 'ko' && !template) return trimmed;
    if (template) return template.replace(/\$(\d)/g, (_, i: string) => m[Number(i)] ?? '');
  }

  // "기본값 (...)" / "컨테이너 기본값 (...)"
  const mDefault = /^(?:컨테이너 )?기본값\s*\((.+)\)$/.exec(trimmed);
  if (mDefault) {
    const inner = mDefault[1];
    switch (locale) {
      case 'en':
        return `Default (${inner})`;
      case 'ko':
        return `기본값 (${inner})`;
      case 'ja':
        return `標準 (${inner})`;
      case 'zh-Hans':
        return `默认 (${inner})`;
      case 'zh-Hant':
        return `預設 (${inner})`;
      case 'de':
        return `Standard (${inner})`;
      case 'fr':
        return `Par défaut (${inner})`;
      case 'es':
        return `Predeterminado (${inner})`;
      case 'pt-BR':
        return `Padrão (${inner})`;
      case 'ru':
        return `По умолчанию (${inner})`;
    }
  }

  // "D: 드라이브" .. "Z: 드라이브"
  const mDrive = /^([A-Z]):\s*드라이브$/.exec(trimmed);
  if (mDrive) {
    const letter = mDrive[1];
    switch (locale) {
      case 'en':
        return `Drive ${letter}:`;
      case 'ko':
        return trimmed;
      case 'ja':
        return `${letter}: ドライブ`;
      case 'zh-Hans':
        return `${letter}: 驱动器`;
      case 'zh-Hant':
        return `${letter}: 磁碟機`;
      case 'de':
        return `Laufwerk ${letter}:`;
      case 'fr':
        return `Disque ${letter}:`;
      case 'es':
        return `Unidad ${letter}:`;
      case 'pt-BR':
        return `Unidade ${letter}:`;
      case 'ru':
        return `Диск ${letter}:`;
    }
  }

  // "실행 항목 (N)" / "수록된 고전 게임 / 실행 타겟 (N)"
  const mTargetsHeader = /^(?:실행 항목|수록된 고전 게임 \/ 실행 타겟|컨테이너 내부 등록된 (?:게임 \/ )?실행 타겟)\s*\((\d+)\)$/.exec(trimmed);
  if (mTargetsHeader) {
    const n = mTargetsHeader[1];
    switch (locale) {
      case 'en':
        return `Launch Items (${n})`;
      case 'ko':
        return `실행 항목 (${n})`;
      case 'ja':
        return `起動項目 (${n})`;
      case 'zh-Hans':
        return `启动项 (${n})`;
      case 'zh-Hant':
        return `啟動項目 (${n})`;
      case 'de':
        return `Startelemente (${n})`;
      case 'fr':
        return `Éléments de lancement (${n})`;
      case 'es':
        return `Elementos de inicio (${n})`;
      case 'pt-BR':
        return `Itens de inicialização (${n})`;
      case 'ru':
        return `Элементы запуска (${n})`;
    }
  }

  // "N개 실행 중"
  const mRunningCount = /^(\d+)개 실행 중$/.exec(trimmed);
  if (mRunningCount) {
    const n = mRunningCount[1];
    switch (locale) {
      case 'ko': return `${n}개 실행 중`;
      case 'en': return `${n} running`;
      case 'ja': return `${n} 個実行中`;
      case 'zh-Hans': return `${n} 个运行中`;
      case 'zh-Hant': return `${n} 個執行中`;
      case 'de': return `${n} aktiv`;
      case 'fr': return `${n} en cours`;
      case 'es': return `${n} en ejecución`;
      case 'pt-BR': return `${n} em execução`;
      case 'ru': return `${n} запущено`;
    }
  }

  // "실행 엔진이 X로 변경되었습니다."
  const mEngineChanged = /^실행 엔진이 (.+)로 변경되었습니다\.$/.exec(trimmed);
  if (mEngineChanged) {
    const eng = mEngineChanged[1];
    switch (locale) {
      case 'en':
        return `Execution engine changed to ${eng}.`;
      case 'ko':
        return trimmed;
      case 'ja':
        return `実行エンジンを ${eng} に変更しました。`;
      case 'zh-Hans':
        return `运行引擎已更改为 ${eng}。`;
      case 'zh-Hant':
        return `執行引擎已變更為 ${eng}。`;
      case 'de':
        return `Ausführungs-Engine wurde auf ${eng} geändert.`;
      case 'fr':
        return `Le moteur d’exécution a été changé en ${eng}.`;
      case 'es':
        return `El motor de ejecución se ha cambiado a ${eng}.`;
      case 'pt-BR':
        return `O motor de execução foi alterado para ${eng}.`;
      case 'ru':
        return `Движок выполнения изменён на ${eng}.`;
    }
  }

  // "3D 그래픽 백엔드가 X로 변경되었습니다."
  const mGfxChanged = /^3D 그래픽 백엔드가 (.+)로 변경되었습니다\.$/.exec(trimmed);
  if (mGfxChanged) {
    const gfx = mGfxChanged[1];
    switch (locale) {
      case 'en':
        return `3D graphics renderer changed to ${gfx}.`;
      case 'ko':
        return trimmed;
      case 'ja':
        return `3D グラフィックレンダラーを ${gfx} に変更しました。`;
      case 'zh-Hans':
        return `3D 图形渲染器已更改为 ${gfx}。`;
      case 'zh-Hant':
        return `3D 圖形算繪器已變更為 ${gfx}。`;
      case 'de':
        return `3D-Grafik-Renderer wurde auf ${gfx} geändert.`;
      case 'fr':
        return `Le moteur de rendu 3D a été changé en ${gfx}.`;
      case 'es':
        return `El renderizador gráfico 3D se ha cambiado a ${gfx}.`;
      case 'pt-BR':
        return `O renderizador gráfico 3D foi alterado para ${gfx}.`;
      case 'ru':
        return `Графический 3D-рендерер изменён на ${gfx}.`;
    }
  }

  // "컨테이너 설정(X)이 활성화/비활성화되었습니다."
  const mToggleChanged = /^(?:컨테이너|Windows 환경) 설정\((.+)\)이 (활성화|비활성화)되었습니다\.$/.exec(trimmed);
  if (mToggleChanged) {
    const [, key, stateKo] = mToggleChanged;
    const isOn = stateKo === '활성화';
    switch (locale) {
      case 'en':
        return `Windows environment setting (${key}) ${isOn ? 'enabled' : 'disabled'}.`;
      case 'ko':
        return `Windows 환경 설정(${key})이 ${stateKo}되었습니다.`;
      case 'ja':
        return `Windows 環境設定 (${key}) を${isOn ? '有効化' : '無効化'}しました。`;
      case 'zh-Hans':
        return `Windows 环境设置 (${key}) 已${isOn ? '启用' : '禁用'}。`;
      case 'zh-Hant':
        return `Windows 環境設定 (${key}) 已${isOn ? '啟用' : '停用'}。`;
      case 'de':
        return `Umgebungseinstellung (${key}) wurde ${isOn ? 'aktiviert' : 'deaktiviert'}.`;
      case 'fr':
        return `Le réglage de l’environnement Windows (${key}) a été ${isOn ? 'activé' : 'désactivé'}.`;
      case 'es':
        return `El ajuste del entorno de Windows (${key}) se ha ${isOn ? 'activado' : 'desactivado'}.`;
      case 'pt-BR':
        return `A configuração do ambiente Windows (${key}) foi ${isOn ? 'ativada' : 'desativada'}.`;
      case 'ru':
        return `Параметр среды Windows (${key}) ${isOn ? 'включён' : 'отключён'}.`;
    }
  }

  // "게임 스캔 완료: N개의 신규 게임이 발견되었습니다 (총 M개 타겟)."
  const mScanDone = /^게임 스캔 완료:\s*(\d+)개의 신규 게임이 발견되었습니다\s*\(총\s*(\d+)개 타겟\)\.$/.exec(trimmed);
  if (mScanDone) {
    const [, found, total] = mScanDone;
    switch (locale) {
      case 'en':
        return `Game scan complete: ${found} new game(s) found (${total} total targets).`;
      case 'ko':
        return trimmed;
      case 'ja':
        return `ゲームスキャン完了: ${found} 個の新規ゲームが見つかりました (合計 ${total} ターゲット)。`;
      case 'zh-Hans':
        return `游戏扫描完成：发现 ${found} 个新游戏（共 ${total} 个目标）。`;
      case 'zh-Hant':
        return `遊戲掃描完成：發現 ${found} 個新遊戲（共 ${total} 個目標）。`;
      case 'de':
        return `Spielescan abgeschlossen: ${found} neue(s) Spiel(e) gefunden (${total} Ziele insgesamt).`;
      case 'fr':
        return `Analyse terminée : ${found} nouveau(x) jeu(x) détecté(s) (${total} cibles au total).`;
      case 'es':
        return `Escaneo completado: se encontraron ${found} juego(s) nuevo(s) (${total} objetivos en total).`;
      case 'pt-BR':
        return `Verificação concluída: ${found} novo(s) jogo(s) encontrado(s) (${total} alvos no total).`;
      case 'ru':
        return `Сканирование завершено: найдено новых игр — ${found} (всего целей: ${total}).`;
    }
  }

  // "게임 스캔 완료: N개 신규 발견 (총 M개 타겟)"
  const mScanDoneShort = /^게임 스캔 완료:\s*(\d+)개 신규 발견\s*\(총\s*(\d+)개 타겟\)(?: · 설치된 프로그램 (\d+))?$/.exec(trimmed);
  if (mScanDoneShort) {
    const [, found, total, programs] = mScanDoneShort;
    const suffix = programs ? ` · ${EXACT_PHRASES['Installed programs'][locale]} ${programs}` : '';
    switch (locale) {
      case 'en':
        return `Game scan complete: ${found} new found (${total} total targets)${suffix}`;
      case 'ko':
        return trimmed;
      case 'ja':
        return `ゲームスキャン完了: ${found} 個の新規検出 (合計 ${total} ターゲット)${suffix}`;
      case 'zh-Hans':
        return `游戏扫描完成：新发现 ${found} 个（共 ${total} 个目标）${suffix}`;
      case 'zh-Hant':
        return `遊戲掃描完成：新發現 ${found} 個（共 ${total} 個目標）${suffix}`;
      case 'de':
        return `Spielescan abgeschlossen: ${found} neu gefunden (${total} Ziele insgesamt)${suffix}`;
      case 'fr':
        return `Analyse terminée : ${found} nouveau(x) trouvé(s) (${total} cibles au total)${suffix}`;
      case 'es':
        return `Escaneo completado: ${found} nuevo(s) encontrado(s) (${total} objetivos en total)${suffix}`;
      case 'pt-BR':
        return `Verificação concluída: ${found} novo(s) encontrado(s) (${total} alvos no total)${suffix}`;
      case 'ru':
        return `Сканирование завершено: найдено новых — ${found} (всего целей: ${total})${suffix}`;
    }
  }

  // "X 실행 완료" / "X 실행이 시작되었습니다."
  const mLaunched = /^(.+)\s*실행이 시작되었습니다\.$/.exec(trimmed);
  if (mLaunched) {
    const name = mLaunched[1];
    switch (locale) {
      case 'en':
        return `Launched ${name}.`;
      case 'ko':
        return trimmed;
      case 'ja':
        return `${name} の起動を開始しました。`;
      case 'zh-Hans':
        return `已启动 ${name}。`;
      case 'zh-Hant':
        return `已啟動 ${name}。`;
      case 'de':
        return `${name} wurde gestartet.`;
      case 'fr':
        return `Lancement de ${name} démarré.`;
      case 'es':
        return `Se ha iniciado ${name}.`;
      case 'pt-BR':
        return `${name} foi iniciado.`;
      case 'ru':
        return `Запуск ${name} начат.`;
    }
  }

  const mUtilDone = /^(.+)\s*실행 완료$/.exec(trimmed);
  if (mUtilDone) {
    const name = mUtilDone[1];
    switch (locale) {
      case 'en':
        return `Completed ${name}`;
      case 'ko':
        return trimmed;
      case 'ja':
        return `${name} の実行が完了しました`;
      case 'zh-Hans':
        return `已完成 ${name}`;
      case 'zh-Hant':
        return `已完成 ${name}`;
      case 'de':
        return `${name} abgeschlossen`;
      case 'fr':
        return `${name} terminé`;
      case 'es':
        return `${name} completado`;
      case 'pt-BR':
        return `${name} concluído`;
      case 'ru':
        return `${name} выполнено`;
    }
  }

  // "Stage X/Y: Label…"
  const mStage = /^Stage\s+(\d+)\/(\d+):\s*(.+)$/.exec(trimmed);
  if (mStage) {
    const [, cur, tot, rawRest] = mStage;
    const rest = locale === 'en' ? rawRest : translateDynamicPattern(rawRest, locale) ?? rawRest;
    switch (locale) {
      case 'en':
        return trimmed;
      case 'ko':
        return `단계 ${cur}/${tot}: ${rest}`;
      case 'ja':
        return `ステージ ${cur}/${tot}: ${rest}`;
      case 'zh-Hans':
        return `阶段 ${cur}/${tot}: ${rest}`;
      case 'zh-Hant':
        return `階段 ${cur}/${tot}: ${rest}`;
      case 'de':
        return `Schritt ${cur}/${tot}: ${rest}`;
      case 'fr':
        return `Étape ${cur}/${tot} : ${rest}`;
      case 'es':
        return `Etapa ${cur}/${tot}: ${rest}`;
      case 'pt-BR':
        return `Etapa ${cur}/${tot}: ${rest}`;
      case 'ru':
        return `Этап ${cur}/${tot}: ${rest}`;
    }
  }

  // "X is ready" (Wizard Done step)
  const mReady = /^(.+)\s+is ready$/.exec(trimmed);
  if (mReady) {
    const name = mReady[1];
    switch (locale) {
      case 'en':
        return trimmed;
      case 'ko':
        return `${name} 준비 완료`;
      case 'ja':
        return `${name} の準備ができました`;
      case 'zh-Hans':
        return `${name} 已就绪`;
      case 'zh-Hant':
        return `${name} 已就緒`;
      case 'de':
        return `${name} ist bereit`;
      case 'fr':
        return `${name} est prêt`;
      case 'es':
        return `${name} está listo`;
      case 'pt-BR':
        return `${name} está pronto`;
      case 'ru':
        return `${name} готово к работе`;
    }
  }

  // "X installed. Choose which program Exevery should open."
  const mInstalledPick = /^(.+)\s+installed\.\s*Choose which program Exevery should open\.$/.exec(trimmed);
  if (mInstalledPick) {
    const name = mInstalledPick[1];
    switch (locale) {
      case 'en':
        return trimmed;
      case 'ko':
        return `${name} 설치가 완료되었습니다. Exevery가 실행할 프로그램을 선택하세요.`;
      case 'ja':
        return `${name} がインストールされました。起動するプログラムを選択してください。`;
      case 'zh-Hans':
        return `${name} 已安装。请选择 Exevery 要启动的程序。`;
      case 'zh-Hant':
        return `${name} 已安裝。請選擇 Exevery 要啟動的程式。`;
      case 'de':
        return `${name} wurde installiert. Wählen Sie das Programm aus, das Exevery starten soll.`;
      case 'fr':
        return `${name} est installé. Choisissez le programme qu’Exevery doit ouvrir.`;
      case 'es':
        return `${name} se ha instalado. Elige qué programa debe abrir Exevery.`;
      case 'pt-BR':
        return `${name} foi instalado. Escolha qual programa o Exevery deve abrir.`;
      case 'ru':
        return `${name} установлено. Выберите программу, которую должен запускать Exevery.`;
    }
  }

  // Opening / Install progress bar labels & sublabels (openSessionState.ts)
  const mStepOf = /^Step\s+(\d+)\s+of\s+(\d+)\s*·\s*(.+)$/.exec(trimmed);
  if (mStepOf) {
    const [, stepStr, totalStr, rest] = mStepOf;
    const translatedRest = translateProgressRest(rest, locale);
    switch (locale) {
      case 'en':
        return `Step ${stepStr} of ${totalStr} · ${translatedRest}`;
      case 'ko':
        return `${totalStr}단계 중 ${stepStr}단계 · ${translatedRest}`;
      case 'ja':
        return `ステップ ${stepStr} / ${totalStr} · ${translatedRest}`;
      case 'zh-Hans':
        return `第 ${stepStr} / ${totalStr} 步 · ${translatedRest}`;
      case 'zh-Hant':
        return `第 ${stepStr} / ${totalStr} 步 · ${translatedRest}`;
      case 'de':
        return `Schritt ${stepStr} von ${totalStr} · ${translatedRest}`;
      case 'fr':
        return `Étape ${stepStr} sur ${totalStr} · ${translatedRest}`;
      case 'es':
        return `Paso ${stepStr} de ${totalStr} · ${translatedRest}`;
      case 'pt-BR':
        return `Etapa ${stepStr} de ${totalStr} · ${translatedRest}`;
      case 'ru':
        return `Шаг ${stepStr} из ${totalStr} · ${translatedRest}`;
    }
  }

  // Install stage labels & Opening progress labels
  const stageMap: Record<string, Record<CanonicalLocale, string>> = {
    'Preparing environment': {
      en: 'Preparing environment',
      ko: '실행 환경 준비 중',
      ja: '実行環境を準備中',
      'zh-Hans': '正在准备运行环境',
      'zh-Hant': '正在準備執行環境',
      de: 'Umgebung wird vorbereitet',
      fr: 'Préparation de l’environnement',
      es: 'Preparando el entorno',
      'pt-BR': 'Preparando o ambiente',
      ru: 'Подготовка окружения',
    },
    'Preparing environment…': {
      en: 'Preparing environment…',
      ko: '실행 환경 준비 중…',
      ja: '実行環境を準備中…',
      'zh-Hans': '正在准备运行环境…',
      'zh-Hant': '正在準備執行環境…',
      de: 'Umgebung wird vorbereitet…',
      fr: 'Préparation de l’environnement…',
      es: 'Preparando el entorno…',
      'pt-BR': 'Preparando o ambiente…',
      ru: 'Подготовка окружения…',
    },
    'Runtime check': {
      en: 'Runtime check',
      ko: '런타임 구성 점검 중',
      ja: 'ランタイム構成を確認中',
      'zh-Hans': '正在检查运行时组件',
      'zh-Hant': '正在檢查執行階段元件',
      de: 'Laufzeitprüfung',
      fr: 'Vérification de l’environnement d’exécution',
      es: 'Comprobación del entorno de ejecución',
      'pt-BR': 'Verificação do ambiente de execução',
      ru: 'Проверка среды выполнения',
    },
    'Runtime check…': {
      en: 'Runtime check…',
      ko: '런타임 구성 점검 중…',
      ja: 'ランタイム構成を確認中…',
      'zh-Hans': '正在检查运行时组件…',
      'zh-Hant': '正在檢查執行階段元件…',
      de: 'Laufzeitprüfung…',
      fr: 'Vérification de l’environnement d’exécution…',
      es: 'Comprobación del entorno de ejecución…',
      'pt-BR': 'Verificação do ambiente de execução…',
      ru: 'Проверка среды выполнения…',
    },
    'Staging files': {
      en: 'Staging files',
      ko: '설치 파일 스테이징 중',
      ja: 'インストールファイルを準備中',
      'zh-Hans': '正在暂存安装文件',
      'zh-Hant': '正在暫存安裝檔案',
      de: 'Dateien werden bereitgestellt',
      fr: 'Préparation des fichiers',
      es: 'Preparando archivos de instalación',
      'pt-BR': 'Preparando arquivos de instalação',
      ru: 'Подготовка файлов установки',
    },
    'Staging files…': {
      en: 'Staging files…',
      ko: '설치 파일 스테이징 중…',
      ja: 'インストールファイルを準備中…',
      'zh-Hans': '正在暂存安装文件…',
      'zh-Hant': '正在暫存安裝檔案…',
      de: 'Dateien werden bereitgestellt…',
      fr: 'Préparation des fichiers…',
      es: 'Preparando archivos de instalación…',
      'pt-BR': 'Preparando arquivos de instalação…',
      ru: 'Подготовка файлов установки…',
    },
    'Installing dependencies': {
      en: 'Installing dependencies',
      ko: '필수 구성 요소 설치 중',
      ja: '必須コンポーネントを導入中',
      'zh-Hans': '正在安装依赖组件',
      'zh-Hant': '正在安裝相依元件',
      de: 'Abhängigkeiten werden installiert',
      fr: 'Installation des dépendances',
      es: 'Instalando dependencias',
      'pt-BR': 'Instalando dependências',
      ru: 'Установка зависимостей',
    },
    'Installing dependencies…': {
      en: 'Installing dependencies…',
      ko: '필수 구성 요소 설치 중…',
      ja: '必須コンポーネントを導入中…',
      'zh-Hans': '正在安装依赖组件…',
      'zh-Hant': '正在安裝相依元件…',
      de: 'Abhängigkeiten werden installiert…',
      fr: 'Installation des dépendances…',
      es: 'Instalando dependencias…',
      'pt-BR': 'Instalando dependências…',
      ru: 'Установка зависимостей…',
    },
    'Running installer': {
      en: 'Running installer',
      ko: '설치 프로그램 실행 중',
      ja: 'インストーラーを実行中',
      'zh-Hans': '正在运行安装程序',
      'zh-Hant': '正在執行安裝程式',
      de: 'Installationsprogramm läuft',
      fr: 'Exécution de l’installateur',
      es: 'Ejecutando instalador',
      'pt-BR': 'Executando instalador',
      ru: 'Запуск установщика',
    },
    'Running installer…': {
      en: 'Running installer…',
      ko: '설치 프로그램 실행 중…',
      ja: 'インストーラーを実行中…',
      'zh-Hans': '正在运行安装程序…',
      'zh-Hant': '正在執行安裝程式…',
      de: 'Installationsprogramm läuft…',
      fr: 'Exécution de l’installateur…',
      es: 'Ejecutando instalador…',
      'pt-BR': 'Executando instalador…',
      ru: 'Запуск установщика…',
    },
    Finalizing: {
      en: 'Finalizing',
      ko: '설치 마무리 중',
      ja: 'インストールを完了中',
      'zh-Hans': '正在完成安装',
      'zh-Hant': '正在完成安裝',
      de: 'Wird abgeschlossen',
      fr: 'Finalisation',
      es: 'Finalizando',
      'pt-BR': 'Finalizando',
      ru: 'Завершение установки',
    },
    'Finalizing…': {
      en: 'Finalizing…',
      ko: '설치 마무리 중…',
      ja: 'インストールを完了中…',
      'zh-Hans': '正在完成安装…',
      'zh-Hant': '正在完成安裝…',
      de: 'Wird abgeschlossen…',
      fr: 'Finalisation…',
      es: 'Finalizando…',
      'pt-BR': 'Finalizando…',
      ru: 'Завершение установки…',
    },
    'Preparing instance': {
      en: 'Preparing instance',
      ko: '설치 준비 중',
      ja: 'インストールを準備中',
      'zh-Hans': '正在准备安装',
      'zh-Hant': '正在準備安裝',
      de: 'Installation wird vorbereitet',
      fr: 'Préparation de l’installation',
      es: 'Preparando la instalación',
      'pt-BR': 'Preparando a instalação',
      ru: 'Подготовка установки',
    },
    'Preparing instance…': {
      en: 'Preparing instance…',
      ko: '설치 준비 중…',
      ja: 'インストールを準備中…',
      'zh-Hans': '正在准备安装…',
      'zh-Hant': '正在準備安裝…',
      de: 'Installation wird vorbereitet…',
      fr: 'Préparation de l’installation…',
      es: 'Preparando la instalación…',
      'pt-BR': 'Preparando a instalação…',
      ru: 'Подготовка установки…',
    },
    'Staging profile': {
      en: 'Staging profile',
      ko: '설치 파일 준비 중',
      ja: 'インストールファイルを準備中',
      'zh-Hans': '正在准备安装文件',
      'zh-Hant': '正在準備安裝檔案',
      de: 'Installationsdateien werden vorbereitet',
      fr: 'Préparation des fichiers d’installation',
      es: 'Preparando los archivos de instalación',
      'pt-BR': 'Preparando os arquivos de instalação',
      ru: 'Подготовка файлов установки',
    },
    'Staging profile…': {
      en: 'Staging profile…',
      ko: '설치 파일 준비 중…',
      ja: 'インストールファイルを準備中…',
      'zh-Hans': '正在准备安装文件…',
      'zh-Hant': '正在準備安裝檔案…',
      de: 'Installationsdateien werden vorbereitet…',
      fr: 'Préparation des fichiers d’installation…',
      es: 'Preparando los archivos de instalación…',
      'pt-BR': 'Preparando os arquivos de instalação…',
      ru: 'Подготовка файлов установки…',
    },
    'Fetching installer': {
      en: 'Fetching installer',
      ko: '설치 프로그램 내려받는 중',
      ja: 'インストーラーをダウンロード中',
      'zh-Hans': '正在下载安装程序',
      'zh-Hant': '正在下載安裝程式',
      de: 'Installationsprogramm wird geladen',
      fr: 'Téléchargement du programme d’installation',
      es: 'Descargando el instalador',
      'pt-BR': 'Baixando o instalador',
      ru: 'Загрузка установщика',
    },
    'Fetching installer…': {
      en: 'Fetching installer…',
      ko: '설치 프로그램 내려받는 중…',
      ja: 'インストーラーをダウンロード中…',
      'zh-Hans': '正在下载安装程序…',
      'zh-Hant': '正在下載安裝程式…',
      de: 'Installationsprogramm wird geladen…',
      fr: 'Téléchargement du programme d’installation…',
      es: 'Descargando el instalador…',
      'pt-BR': 'Baixando o instalador…',
      ru: 'Загрузка установщика…',
    },
    'Verifying installation': {
      en: 'Verifying installation',
      ko: '설치 확인 중',
      ja: 'インストールを確認中',
      'zh-Hans': '正在验证安装',
      'zh-Hant': '正在驗證安裝',
      de: 'Installation wird geprüft',
      fr: 'Vérification de l’installation',
      es: 'Verificando la instalación',
      'pt-BR': 'Verificando a instalação',
      ru: 'Проверка установки',
    },
    'Verifying installation…': {
      en: 'Verifying installation…',
      ko: '설치 확인 중…',
      ja: 'インストールを確認中…',
      'zh-Hans': '正在验证安装…',
      'zh-Hant': '正在驗證安裝…',
      de: 'Installation wird geprüft…',
      fr: 'Vérification de l’installation…',
      es: 'Verificando la instalación…',
      'pt-BR': 'Verificando a instalação…',
      ru: 'Проверка установки…',
    },
    'Preparing Windows environment…': {
      en: 'Preparing Windows environment…',
      ko: 'Windows 환경 준비 중…',
      ja: 'Windows 環境を準備中…',
      'zh-Hans': '正在准备 Windows 环境…',
      'zh-Hant': '正在準備 Windows 環境…',
      de: 'Windows-Umgebung wird vorbereitet…',
      fr: 'Préparation de l’environnement Windows…',
      es: 'Preparando entorno de Windows…',
      'pt-BR': 'Preparando ambiente do Windows…',
      ru: 'Подготовка окружения Windows…',
    },
    'Waiting for the app window…': {
      en: 'Waiting for the app window…',
      ko: '앱 창이 뜨기를 기다리는 중…',
      ja: 'アプリのウィンドウを待っています…',
      'zh-Hans': '正在等待应用窗口…',
      'zh-Hant': '正在等待應用程式視窗…',
      de: 'Warten auf das App-Fenster…',
      fr: 'En attente de la fenêtre de l’app…',
      es: 'Esperando la ventana de la app…',
      'pt-BR': 'Aguardando a janela do app…',
      ru: 'Ожидание окна приложения…',
    },
  };
  if (stageMap[trimmed]) {
    return stageMap[trimmed][locale];
  }
  // "<stage label> — <detail>": the detail comes from the shell or the core.
  const mStageDetail = /^(.+?) — (.+)$/.exec(trimmed);
  if (mStageDetail && stageMap[mStageDetail[1]]) {
    return `${stageMap[mStageDetail[1]][locale]} — ${lookupExactPhrase(mStageDetail[2])?.[locale] ?? mStageDetail[2]}`;
  }

  // "설치된 컨테이너 (N)" / "Installed Containers (N)"
  const mInstalledContainers = /^(?:설치된 (?:컨테이너|Windows 환경)|Installed (?:Containers|Windows Environments))\s*\((\d+)\)$/i.exec(trimmed);
  if (mInstalledContainers) {
    const n = mInstalledContainers[1];
    switch (locale) {
      case 'ko': return `설치된 Windows 환경 (${n})`;
      case 'en': return `Installed Windows Environments (${n})`;
      case 'ja': return `インストール済み (${n})`;
      case 'zh-Hans': return `已安装 Windows 环境 (${n})`;
      case 'zh-Hant': return `已安裝 Windows 環境 (${n})`;
      case 'de': return `Installierte Windows-Umgebungen (${n})`;
      case 'fr': return `Environnements Windows installés (${n})`;
      case 'es': return `Entornos de Windows instalados (${n})`;
      case 'pt-BR': return `Ambientes Windows instalados (${n})`;
      case 'ru': return `Установленные среды Windows (${n})`;
    }
  }

  // "실행 항목 (N)" / "수록된 고전 게임 / 실행 타겟 (N)"
  const mRegTargets = /^(?:실행 항목|수록된 고전 게임 \/ 실행 타겟|컨테이너 내부 등록된 (?:게임 \/ )?실행 타겟)\s*\((\d+)\)$/.exec(trimmed);
  if (mRegTargets) {
    const n = mRegTargets[1];
    switch (locale) {
      case 'ko': return `실행 항목 (${n})`;
      case 'en': return `Launch Items (${n})`;
      case 'ja': return `起動項目 (${n})`;
      case 'zh-Hans': return `启动项 (${n})`;
      case 'zh-Hant': return `啟動項目 (${n})`;
      case 'de': return `Startelemente (${n})`;
      case 'fr': return `Éléments de lancement (${n})`;
      case 'es': return `Elementos de inicio (${n})`;
      case 'pt-BR': return `Itens de inicialização (${n})`;
      case 'ru': return `Элементы запуска (${n})`;
    }
  }

  // "N개 항목" / "N개 타겟"
  const mTargetsCount = /^(\d+)개 (?:항목|타겟)$/.exec(trimmed);
  if (mTargetsCount) {
    const n = mTargetsCount[1];
    switch (locale) {
      case 'ko': return `${n}개 항목`;
      case 'en': return `${n} item${n === '1' ? '' : 's'}`;
      case 'ja': return `${n} 項目`;
      case 'zh-Hans': return `${n} 项`;
      case 'zh-Hant': return `${n} 項`;
      case 'de': return `${n} ${n === '1' ? 'Element' : 'Elemente'}`;
      case 'fr': return `${n} élément${n === '1' ? '' : 's'}`;
      case 'es': return `${n} elemento${n === '1' ? '' : 's'}`;
      case 'pt-BR': return `${n} ${n === '1' ? 'item' : 'itens'}`;
      case 'ru': return `${n} элем.`;
    }
  }

  // "빠른 폴더 & 컨테이너 도구 (...)"
  const mQuickTools = /^빠른 폴더 (?:&|및) (?:컨테이너 )?도구(?:\s*\((.+)\))?$/.exec(trimmed);
  if (mQuickTools) {
    switch (locale) {
      case 'ko': return '빠른 작업';
      case 'en': return 'Quick Actions';
      case 'ja': return 'クイックアクション';
      case 'zh-Hans': return '快捷操作';
      case 'zh-Hant': return '快速動作';
      case 'de': return 'Schnellaktionen';
      case 'fr': return 'Actions rapides';
      case 'es': return 'Acciones rápidas';
      case 'pt-BR': return 'Ações rápidas';
      case 'ru': return 'Быстрые действия';
    }
  }

  // "컨테이너 기본값 (...)"
  const mDefaultRenderer = /^컨테이너 기본값\s*\((.+)\)$/.exec(trimmed);
  if (mDefaultRenderer) {
    const r = mDefaultRenderer[1];
    switch (locale) {
      case 'ko': return `기본값 (${r})`;
      case 'en': return `Default (${r})`;
      case 'ja': return `標準 (${r})`;
      case 'zh-Hans': return `默认 (${r})`;
      case 'zh-Hant': return `預設 (${r})`;
      case 'de': return `Standard (${r})`;
      case 'fr': return `Par défaut (${r})`;
      case 'es': return `Predeterminado (${r})`;
      case 'pt-BR': return `Padrão (${r})`;
      case 'ru': return `По умолчанию (${r})`;
    }
  }

  // "N app(s) installed" / "no apps installed"
  if (trimmed === 'no apps installed') {
    switch (locale) {
      case 'ko': return '설치된 앱 없음';
      case 'en': return 'no apps installed';
      case 'ja': return 'インストール済みアプリなし';
      case 'zh-Hans': return '暂无已安装应用';
      case 'zh-Hant': return '尚無已安裝應用程式';
      case 'de': return 'Keine Apps installiert';
      case 'fr': return 'Aucune application installée';
      case 'es': return 'Sin aplicaciones instaladas';
      case 'pt-BR': return 'Nenhum aplicativo instalado';
      case 'ru': return 'Нет установленных приложений';
    }
  }
  const mAppsInstalled = /^(\d+) apps? installed$/.exec(trimmed);
  if (mAppsInstalled) {
    const n = mAppsInstalled[1];
    switch (locale) {
      case 'ko': return `${n}개 앱 설치됨`;
      case 'en': return trimmed;
      case 'ja': return `${n} 個のアプリ`;
      case 'zh-Hans': return `已安装 ${n} 个应用`;
      case 'zh-Hant': return `已安裝 ${n} 個應用程式`;
      case 'de': return `${n} App${n === '1' ? '' : 's'} installiert`;
      case 'fr': return `${n} application${n === '1' ? '' : 's'} installée${n === '1' ? '' : 's'}`;
      case 'es': return `${n} aplicación${n === '1' ? '' : 'es'} instalada${n === '1' ? '' : 's'}`;
      case 'pt-BR': return `${n} aplicativo${n === '1' ? '' : 's'} instalado${n === '1' ? '' : 's'}`;
      case 'ru': return `Установлено приложений: ${n}`;
    }
  }

  // "N app(s) running"
  const mAppsRunning = /^(\d+) apps? running$/.exec(trimmed);
  if (mAppsRunning) {
    const n = mAppsRunning[1];
    switch (locale) {
      case 'ko': return `${n}개 앱 실행 중`;
      case 'en': return trimmed;
      case 'ja': return `${n} 個のアプリが実行中`;
      case 'zh-Hans': return `${n} 个应用正在运行`;
      case 'zh-Hant': return `${n} 個應用程式執行中`;
      case 'de': return `${n} App${n === '1' ? '' : 's'} aktiv`;
      case 'fr': return `${n} application${n === '1' ? '' : 's'} en cours`;
      case 'es': return `${n} aplicación${n === '1' ? '' : 'es'} en ejecución`;
      case 'pt-BR': return `${n} aplicativo${n === '1' ? '' : 's'} em execução`;
      case 'ru': return `Запущено приложений: ${n}`;
    }
  }

  // Disk space pre-check error: "Not enough free disk space at <path> (<phase>): required <req>, available <avail>."
  const mDiskSpace = /^Not enough free disk space at (.+?) \((before download|before decompress)\): required ([^,]+), available (.+?)(?:\.\s*(Free up disk space on the target volume and try again\.)|\.?)$/i.exec(trimmed);
  if (mDiskSpace) {
    const [, targetPath, phaseRaw, req, avail, hasAction] = mDiskSpace;
    const isDownload = phaseRaw.toLowerCase() === 'before download';
    switch (locale) {
      case 'ko': {
        const phaseKo = isDownload ? '다운로드 전' : '압축 해제 전';
        const actionKo = hasAction ? ' 대상 볼륨의 디스크 여유 공간을 확보한 후 다시 시도하세요.' : '';
        return `디스크 여유 공간이 부족합니다 (${phaseKo}, 경로: ${targetPath}): 필요 용량 ${req}, 사용 가능 용량 ${avail}.${actionKo}`;
      }
      case 'en':
        return trimmed.endsWith('.') ? trimmed : `${trimmed}.`;
      case 'ja': {
        const phaseJa = isDownload ? 'ダウンロード前' : '展開前';
        const actionJa = hasAction ? ' 対象ボリュームの空き容量を確保してから再試行してください。' : '';
        return `ディスクの空き容量が不足しています (${phaseJa}, パス: ${targetPath}): 必要 ${req}, 利用可能 ${avail}。${actionJa}`;
      }
      case 'zh-Hans': {
        const phaseZh = isDownload ? '下载前' : '解压前';
        const actionZh = hasAction ? ' 请释放目标磁盘空间后重试。' : '';
        return `磁盘可用空间不足 (${phaseZh}, 路径: ${targetPath})：需要 ${req}，可用 ${avail}。${actionZh}`;
      }
      case 'zh-Hant': {
        const phaseZhHant = isDownload ? '下載前' : '解壓縮前';
        const actionZhHant = hasAction ? ' 請釋放目標磁碟空間後再試一次。' : '';
        return `磁碟可用空間不足 (${phaseZhHant}, 路徑: ${targetPath})：需要 ${req}，可用 ${avail}。${actionZhHant}`;
      }
      case 'de': {
        const phaseDe = isDownload ? 'vor dem Download' : 'vor dem Entpacken';
        const actionDe = hasAction ? ' Geben Sie Speicherplatz auf dem Zielvolume frei und versuchen Sie es erneut.' : '';
        return `Nicht genügend freier Speicherplatz unter ${targetPath} (${phaseDe}): erforderlich ${req}, verfügbar ${avail}.${actionDe}`;
      }
      case 'fr': {
        const phaseFr = isDownload ? 'avant téléchargement' : 'avant extraction';
        const actionFr = hasAction ? ' Libérez de l’espace disque sur le volume cible et réessayez.' : '';
        return `Espace disque insuffisant sur ${targetPath} (${phaseFr}) : requis ${req}, disponible ${avail}.${actionFr}`;
      }
      case 'es': {
        const phaseEs = isDownload ? 'antes de descargar' : 'antes de descomprimir';
        const actionEs = hasAction ? ' Libera espacio en disco en el volumen de destino e inténtalo de nuevo.' : '';
        return `No hay suficiente espacio libre en disco en ${targetPath} (${phaseEs}): requerido ${req}, disponible ${avail}.${actionEs}`;
      }
      case 'pt-BR': {
        const phasePt = isDownload ? 'antes do download' : 'antes da extração';
        const actionPt = hasAction ? ' Libere espaço em disco no volume de destino e tente novamente.' : '';
        return `Espaço livre em disco insuficiente em ${targetPath} (${phasePt}): necessário ${req}, disponível ${avail}.${actionPt}`;
      }
      case 'ru': {
        const phaseRu = isDownload ? 'перед загрузкой' : 'перед распаковкой';
        const actionRu = hasAction ? ' Освободите место на целевом томе и повторите попытку.' : '';
        return `Недостаточно свободного места на диске ${targetPath} (${phaseRu}): требуется ${req}, доступно ${avail}.${actionRu}`;
      }
    }
  }

  const mStepBadge = /^Step\s+(\d+)\/(\d+)$/i.exec(trimmed);
  if (mStepBadge) {
    const [, step, total] = mStepBadge;
    switch (locale) {
      case 'ko': return `단계 ${step}/${total}`;
      case 'en': return `Step ${step}/${total}`;
      case 'ja': return `ステップ ${step}/${total}`;
      case 'zh-Hans': return `步骤 ${step}/${total}`;
      case 'zh-Hant': return `步驟 ${step}/${total}`;
      case 'de': return `Schritt ${step}/${total}`;
      case 'fr': return `Étape ${step}/${total}`;
      case 'es': return `Paso ${step}/${total}`;
      case 'pt-BR': return `Etapa ${step}/${total}`;
      case 'ru': return `Шаг ${step}/${total}`;
    }
  }

  // Rate limit (HTTP 429) message with retry_after_seconds
  const mRateLimit = /^(?:Rate limit reached \(HTTP 429\)\. Too many requests in a short window\.(?:\s*Please wait (\d+) seconds and try again\.)?|Please wait (\d+) seconds and try again\.)$/i.exec(trimmed);
  if (mRateLimit) {
    const secs = mRateLimit[1] ?? mRateLimit[2];
    const onlyWait = /^Please wait/i.test(trimmed);
    switch (locale) {
      case 'ko':
        if (onlyWait) return `${secs}초 후에 다시 시도해 주세요.`;
        return secs
          ? `요청 한도를 초과했습니다 (HTTP 429). 짧은 시간에 너무 많은 요청이 발생했습니다. ${secs}초 후에 다시 시도해 주세요.`
          : '요청 한도를 초과했습니다 (HTTP 429). 짧은 시간에 너무 많은 요청이 발생했습니다.';
      case 'en':
        return trimmed;
      case 'ja':
        if (onlyWait) return `${secs}秒待ってから再試行してください。`;
        return secs
          ? `レート制限に達しました (HTTP 429)。短時間にリクエストが集中しています。${secs}秒待ってから再試行してください。`
          : 'レート制限に達しました (HTTP 429)。短時間にリクエストが集中しています。';
      case 'zh-Hans':
        if (onlyWait) return `请等待 ${secs} 秒后重试。`;
        return secs
          ? `已达到请求速率限制 (HTTP 429)。短时间内请求过多，请等待 ${secs} 秒后重试。`
          : '已达到请求速率限制 (HTTP 429)。短时间内请求过多。';
      case 'zh-Hant':
        if (onlyWait) return `請等待 ${secs} 秒後再試一次。`;
        return secs
          ? `已達到請求速率限制 (HTTP 429)。短時間內請求過多，請等待 ${secs} 秒後再試一次。`
          : '已達到請求速率限制 (HTTP 429)。短時間內請求過多。';
      case 'de':
        if (onlyWait) return `Bitte warten Sie ${secs} Sekunden und versuchen Sie es erneut.`;
        return secs
          ? `Ratenbegrenzung erreicht (HTTP 429). Zu viele Anfragen in kurzer Zeit. Bitte warten Sie ${secs} Sekunden und versuchen Sie es erneut.`
          : 'Ratenbegrenzung erreicht (HTTP 429). Zu viele Anfragen in kurzer Zeit.';
      case 'fr':
        if (onlyWait) return `Veuillez patienter ${secs} secondes avant de réessayer.`;
        return secs
          ? `Limite de requêtes atteinte (HTTP 429). Trop de requêtes en peu de temps. Veuillez patienter ${secs} secondes avant de réessayer.`
          : 'Limite de requêtes atteinte (HTTP 429). Trop de requêtes en peu de temps.';
      case 'es':
        if (onlyWait) return `Espera ${secs} segundos e inténtalo de nuevo.`;
        return secs
          ? `Límite de solicitudes alcanzado (HTTP 429). Demasiadas solicitudes en poco tiempo. Espera ${secs} segundos e inténtalo de nuevo.`
          : 'Límite de solicitudes alcanzado (HTTP 429). Demasiadas solicitudes en poco tiempo.';
      case 'pt-BR':
        if (onlyWait) return `Aguarde ${secs} segundos e tente novamente.`;
        return secs
          ? `Limite de requisições atingido (HTTP 429). Muitas solicitações em um curto período. Aguarde ${secs} segundos e tente novamente.`
          : 'Limite de requisições atingido (HTTP 429). Muitas solicitações em um curto período.';
      case 'ru':
        if (onlyWait) return `Подождите ${secs} сек. и повторите попытку.`;
        return secs
          ? `Превышен лимит запросов (HTTP 429). Слишком много запросов за короткое время. Подождите ${secs} сек. и повторите попытку.`
          : 'Превышен лимит запросов (HTTP 429). Слишком много запросов за короткое время.';
    }
  }

  for (const pattern of more) {
    const text = pattern(trimmed, locale);
    if (text !== null) return text;
  }

  // "<Summary> <Action>" from errorCopy.ts, where both sentences are exact phrases.
  const sentenceSplit = /^(.+?\.)\s+(.+)$/.exec(trimmed);
  if (sentenceSplit) {
    const [, first, second] = sentenceSplit;
    const p1 = EXACT_PHRASES[first];
    const p2 = EXACT_PHRASES[second];
    if (p1 && p2) {
      return `${p1[locale]} ${p2[locale]}`;
    }
  }

  return null;
}

function translateProgressRest(rest: string, locale: CanonicalLocale): string {
  const parts = rest.split(/\s*·\s*/);
  const translated = parts.map((p) => {
    const mElapsed = /^Elapsed\s+(.+)$/.exec(p);
    if (mElapsed) {
      const t = mElapsed[1];
      switch (locale) {
        case 'en':
          return p;
        case 'ko':
          return `경과 ${t}`;
        case 'ja':
          return `経過 ${t}`;
        case 'zh-Hans':
          return `已用时 ${t}`;
        case 'zh-Hant':
          return `已耗時 ${t}`;
        case 'de':
          return `Verstrichen: ${t}`;
        case 'fr':
          return `Écoulé : ${t}`;
        case 'es':
          return `Transcurrido: ${t}`;
        case 'pt-BR':
          return `Decorrido: ${t}`;
        case 'ru':
          return `Прошло ${t}`;
      }
    }
    const mEst = /^Est\.\s*(.+)$/.exec(p);
    if (mEst) {
      const t = mEst[1];
      switch (locale) {
        case 'en':
          return p;
        case 'ko':
          return `예상 ${t}`;
        case 'ja':
          return `目安 ${t}`;
        case 'zh-Hans':
          return `预计 ${t}`;
        case 'zh-Hant':
          return `預計 ${t}`;
        case 'de':
          return `Ca. ${t}`;
        case 'fr':
          return `Est. ${t}`;
        case 'es':
          return `Est. ${t}`;
        case 'pt-BR':
          return `Est. ${t}`;
        case 'ru':
          return `Оценка: ${t}`;
      }
    }
    if (p === 'First launch initializes the container') {
      switch (locale) {
        case 'en':
          return 'First launch sets up the Windows environment';
        case 'ko':
          return '첫 실행 시 Windows 환경을 초기화합니다';
        case 'ja':
          return '初回起動時は Windows 環境を初期化します';
        case 'zh-Hans':
          return '首次启动将初始化 Windows 环境';
        case 'zh-Hant':
          return '首次啟動將初始化 Windows 環境';
        case 'de':
          return 'Beim ersten Start wird die Windows-Umgebung initialisiert';
        case 'fr':
          return 'Le premier lancement initialise l’environnement Windows';
        case 'es':
          return 'El primer inicio inicializa el entorno de Windows';
        case 'pt-BR':
          return 'A primeira inicialização prepara o ambiente Windows';
        case 'ru':
          return 'При первом запуске выполняется инициализация среды Windows';
      }
    }
    return p;
  });
  return translated.join(' · ');
}
