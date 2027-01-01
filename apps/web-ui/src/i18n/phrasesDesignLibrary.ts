import type { PhraseEntry } from './types';

const p = (en: string, ko: string, ja: string, hans: string, hant: string, de: string, fr: string, es: string, pt: string, ru: string): [string, PhraseEntry] =>
  [en, { en, ko, ja, 'zh-Hans': hans, 'zh-Hant': hant, de, fr, es, 'pt-BR': pt, ru }];

export const PHRASES_DESIGN_LIBRARY: Record<string, PhraseEntry> = Object.fromEntries([
  p('Show as game', '게임으로 표시', 'ゲームとして表示', '显示为游戏', '顯示為遊戲', 'Als Spiel anzeigen', 'Afficher comme jeu', 'Mostrar como juego', 'Mostrar como jogo', 'Показывать как игру'),
  p('Show as app', '앱으로 표시', 'アプリとして表示', '显示为应用', '顯示為 App', 'Als App anzeigen', 'Afficher comme app', 'Mostrar como aplicación', 'Mostrar como app', 'Показывать как приложение'),
  p('For your first app', '첫 앱을 위한 안내', '初めてのアプリのヒント', '首次打开应用时的提示', '首次打開 App 的提示', 'Tipps für die erste App', 'Conseils pour votre première app', 'Consejos para tu primera app', 'Dicas para seu primeiro app', 'Советы для первого приложения'),
  p('An app may take longer to open the first time.', '앱을 처음 열 때는 시간이 더 걸릴 수 있습니다.', 'アプリの初回起動には時間がかかる場合があります。', '首次打开应用可能需要较长时间。', '首次打開 App 可能需要較長時間。', 'Das erste Öffnen einer App kann länger dauern.', 'La première ouverture d’une app peut prendre plus de temps.', 'Una app puede tardar más en abrirse la primera vez.', 'Um app pode demorar mais para abrir pela primeira vez.', 'Первый запуск приложения может занять больше времени.'),
  p('Stop an unresponsive app', '응답하지 않는 앱 종료하기', '応答しないアプリを終了', '停止无响应的应用', '結束沒有回應的 App', 'Nicht reagierende App beenden', 'Fermer une app qui ne répond pas', 'Cerrar una app que no responde', 'Fechar um app que não responde', 'Завершить зависшее приложение'),
  p('This shortcut closes all Windows programs. Save your work first.', '이 단축키는 모든 Windows 프로그램을 종료합니다. 먼저 작업을 저장하세요.', 'このショートカットはすべての Windows プログラムを終了します。先に作業を保存してください。', '此快捷键会关闭所有 Windows 程序。请先保存工作。', '此快速鍵會關閉所有 Windows 程式。請先儲存工作。', 'Dieser Kurzbefehl beendet alle Windows-Programme. Speichere zuerst deine Arbeit.', 'Ce raccourci ferme tous les programmes Windows. Enregistrez d’abord votre travail.', 'Este atajo cierra todos los programas de Windows. Guarda primero tu trabajo.', 'Este atalho fecha todos os programas do Windows. Salve seu trabalho antes.', 'Это сочетание закрывает все программы Windows. Сначала сохраните работу.'),
  p('Open your first app', '첫 앱을 실행하세요', '最初のアプリを開く', '打开第一个应用', '打開第一個 App', 'Erste App öffnen', 'Ouvrir votre première app', 'Abrir tu primera app', 'Abrir seu primeiro app', 'Открыть первое приложение'),
  p('Recent app banner', '최근 실행 배너', '最近使ったアプリのバナー', '最近使用的应用横幅', '最近使用的 App 橫幅', 'Banner für zuletzt verwendete Apps', 'Bannière des apps récentes', 'Banner de apps recientes', 'Banner de apps recentes', 'Баннер недавних приложений'),
  p('Grid view', '격자 보기', 'グリッド表示', '网格视图', '格狀顯示', 'Rasteransicht', 'Vue en grille', 'Vista de cuadrícula', 'Visualização em grade', 'Сетка'),
  p('List view', '목록 보기', 'リスト表示', '列表视图', '列表顯示', 'Listenansicht', 'Vue en liste', 'Vista de lista', 'Visualização em lista', 'Список'),
  p('Library order', '보관함 정렬', 'ライブラリの並べ替え', '库排序', '資料庫排序', 'Bibliothek sortieren', 'Trier la bibliothèque', 'Orden de la biblioteca', 'Ordenar biblioteca', 'Порядок в библиотеке'),
  p('By name', '이름순', '名前順', '按名称', '依名稱', 'Nach Name', 'Par nom', 'Por nombre', 'Por nome', 'По имени'),
  p('By type', '유형별', '種類別', '按类型', '依類型', 'Nach Typ', 'Par type', 'Por tipo', 'Por tipo', 'По типу'),
  p('Last opened', '최근 실행순', '最近使った順', '最近打开', '最近開啟', 'Zuletzt geöffnet', 'Ouverture récente', 'Abiertas recientemente', 'Abertos recentemente', 'Недавно открытые'),
  p('Overview', '개요', '概要', '概览', '概覽', 'Übersicht', 'Aperçu', 'Resumen', 'Visão geral', 'Обзор'),
  p('Installer required', '설치 파일 필요', 'インストーラが必要', '需要安装文件', '需要安裝檔', 'Installationsdatei erforderlich', 'Installeur requis', 'Se necesita instalador', 'Requer instalador', 'Требуется установщик'),
  p('Automatic download', '자동 다운로드', '自動ダウンロード', '自动下载', '自動下載', 'Automatischer Download', 'Téléchargement automatique', 'Descarga automática', 'Download automático', 'Автоматическая загрузка'),
]);
