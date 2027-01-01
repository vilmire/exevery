import type { PhraseEntry } from './types';

// Playing on another display (app/displays.ts).
const p = (en: string, ko: string, ja: string, hans: string, hant: string, de: string, fr: string, es: string, pt: string, ru: string): [string, PhraseEntry] =>
  [en, { en, ko, ja, 'zh-Hans': hans, 'zh-Hant': hant, de, fr, es, 'pt-BR': pt, ru }];

export const PHRASES_DISPLAYS: Record<string, PhraseEntry> = Object.fromEntries([
  p('Where do you want to play?', '어디에서 플레이할까요?', 'どこでプレイしますか？', '要在哪里玩？', '要在哪裡玩？', 'Wo möchtest du spielen?', 'Où voulez-vous jouer ?', '¿Dónde quieres jugar?', 'Onde você quer jogar?', 'Где вы хотите играть?'),
  p('Play on {name}', '{name}에서 플레이', '{name} でプレイ', '在 {name} 上玩', '在 {name} 上玩', 'Auf {name} spielen', 'Jouer sur {name}', 'Jugar en {name}', 'Jogar em {name}', 'Играть на {name}'),
  p('Stay on {name}', '{name}에 그대로', '{name} のまま', '留在 {name}', '留在 {name}', 'Auf {name} bleiben', 'Rester sur {name}', 'Seguir en {name}', 'Continuar em {name}', 'Остаться на {name}'),
  p('Do not ask again for this display', '이 디스플레이는 다시 묻지 않기', 'このディスプレイについては今後確認しない', '不再询问此显示器', '不再詢問此顯示器', 'Für diesen Bildschirm nicht mehr fragen', 'Ne plus demander pour cet écran', 'No volver a preguntar por esta pantalla', 'Não perguntar de novo sobre esta tela', 'Больше не спрашивать об этом дисплее'),
  p('Do not ask again for these displays', '이 디스플레이들은 다시 묻지 않기', 'これらのディスプレイについては今後確認しない', '不再询问这些显示器', '不再詢問這些顯示器', 'Für diese Bildschirme nicht mehr fragen', 'Ne plus demander pour ces écrans', 'No volver a preguntar por estas pantallas', 'Não perguntar de novo sobre estas telas', 'Больше не спрашивать об этих дисплеях'),
  p('Play on another display', '다른 디스플레이에서 플레이', '別のディスプレイでプレイ', '在其他显示器上玩', '在其他顯示器上玩', 'Auf anderem Bildschirm spielen', 'Jouer sur un autre écran', 'Jugar en otra pantalla', 'Jogar em outra tela', 'Играть на другом дисплее'),
  p('What is running moves too.', '실행 중인 게임도 함께 옮겨집니다.', '実行中のものも移動します。', '正在运行的内容也会一起移动。', '正在執行的內容也會一起移動。', 'Was gerade läuft, zieht mit um.', 'Ce qui est en cours est aussi déplacé.', 'Lo que está abierto también se mueve.', 'O que está em execução também muda.', 'Запущенное тоже переместится.'),
  p('{name} is connected again', '{name}이(가) 다시 연결되었습니다', '{name} が再び接続されました', '{name} 已重新连接', '{name} 已重新連接', '{name} ist wieder verbunden', '{name} est de nouveau connecté', '{name} vuelve a estar conectada', '{name} está conectada de novo', '{name} снова подключён'),
  p('Continue there', '거기서 계속하기', 'そちらで続ける', '在那里继续', '在那裡繼續', 'Dort weiterspielen', 'Continuer là-bas', 'Continuar ahí', 'Continuar lá', 'Продолжить там'),
  p('Hold {button}', '{button} 길게 누르기', '{button} を長押し', '按住 {button}', '按住 {button}', '{button} halten', 'Maintenir {button}', 'Mantén {button}', 'Segure {button}', 'Удерживайте {button}'),
  p('Displays', '디스플레이', 'ディスプレイ', '显示器', '顯示器', 'Bildschirme', 'Écrans', 'Pantallas', 'Telas', 'Дисплеи'),
  p('Display to open on', '열 디스플레이', '開くディスプレイ', '打开时使用的显示器', '開啟時使用的顯示器', 'Bildschirm zum Öffnen', 'Écran d’ouverture', 'Pantalla donde se abre', 'Tela em que abre', 'Дисплей для запуска'),
  p('Games open on the first of these that is connected. Your Mac’s display arrangement stays as it is.', '게임은 연결된 디스플레이 중 가장 위에 있는 것에서 열립니다. Mac의 디스플레이 배열은 바뀌지 않습니다.', 'ゲームは、接続中のディスプレイのうち一番上のもので開きます。Mac のディスプレイ配置は変わりません。', '游戏会在已连接的显示器中排在最前的一台上打开。Mac 的显示器排列保持不变。', '遊戲會在已連接的顯示器中排在最前的一台上開啟。Mac 的顯示器排列維持不變。', 'Spiele öffnen sich auf dem obersten verbundenen Bildschirm. Die Bildschirmanordnung deines Mac bleibt unverändert.', 'Les jeux s’ouvrent sur le premier écran connecté de la liste. La disposition des écrans du Mac ne change pas.', 'Los juegos se abren en la primera pantalla conectada de la lista. La disposición de pantallas del Mac no cambia.', 'Os jogos abrem na primeira tela conectada da lista. A disposição de telas do Mac não muda.', 'Игры открываются на первом подключённом дисплее из списка. Расположение дисплеев Mac не меняется.'),
  p('Always', '항상', '常に使う', '始终', '一律使用', 'Immer', 'Toujours', 'Siempre', 'Sempre', 'Всегда'),
  p('Ask', '묻기', '確認する', '询问', '詢問', 'Fragen', 'Demander', 'Preguntar', 'Perguntar', 'Спрашивать'),
  p('Never', '사용 안 함', '使わない', '从不', '永不使用', 'Nie', 'Jamais', 'Nunca', 'Nunca', 'Никогда'),
  p('Last connected', '마지막 연결', '最後の接続', '上次连接', '上次連接', 'Zuletzt verbunden', 'Dernière connexion', 'Última conexión', 'Última conexão', 'Последнее подключение'),
  p('Forget', '지우기', '削除', '忽略', '移除', 'Entfernen', 'Oublier', 'Olvidar', 'Esquecer', 'Забыть'),
  p('Move up', '위로 이동', '上へ移動', '上移', '上移', 'Nach oben', 'Monter', 'Subir', 'Mover para cima', 'Выше'),
  p('Move down', '아래로 이동', '下へ移動', '下移', '下移', 'Nach unten', 'Descendre', 'Bajar', 'Mover para baixo', 'Ниже'),
  p('This Mac’s display', '이 Mac의 디스플레이', 'この Mac のディスプレイ', '此 Mac 的显示器', '此 Mac 的顯示器', 'Bildschirm dieses Mac', 'Écran de ce Mac', 'Pantalla de este Mac', 'Tela deste Mac', 'Дисплей этого Mac'),
  p('When no other is used', '다른 디스플레이를 쓰지 않을 때', 'ほかを使わないとき', '不使用其他显示器时', '不使用其他顯示器時', 'Wenn kein anderer benutzt wird', 'Si aucun autre n’est utilisé', 'Cuando no se usa otra', 'Quando nenhuma outra é usada', 'Когда другие не используются'),
  p('As in the settings', '설정에 따름', '設定に従う', '按照设置', '依照設定', 'Wie in den Einstellungen', 'Comme dans les réglages', 'Según los ajustes', 'Conforme os ajustes', 'Как в настройках'),
  p('Used the next time you open it. If that display is not connected, the settings decide.', '다음에 열 때부터 적용됩니다. 그 디스플레이가 연결되어 있지 않으면 설정에 따릅니다.', '次に開くときから使われます。そのディスプレイが接続されていないときは設定に従います。', '下次打开时生效。如果该显示器未连接，则按照设置。', '下次開啟時生效。如果該顯示器未連接，則依照設定。', 'Gilt ab dem nächsten Öffnen. Ist der Bildschirm nicht verbunden, entscheiden die Einstellungen.', 'Utilisé à la prochaine ouverture. Si cet écran n’est pas connecté, les réglages décident.', 'Se usa la próxima vez que lo abras. Si esa pantalla no está conectada, deciden los ajustes.', 'Vale na próxima vez que você abrir. Se essa tela não estiver conectada, os ajustes decidem.', 'Применится при следующем запуске. Если дисплей не подключён, решают настройки.'),
  p('Save display settings failed.', '디스플레이 설정을 저장하지 못했습니다.', 'ディスプレイ設定を保存できませんでした。', '无法保存显示器设置。', '無法儲存顯示器設定。', 'Bildschirmeinstellungen konnten nicht gesichert werden.', 'Impossible d’enregistrer les réglages d’écran.', 'No se pudieron guardar los ajustes de pantalla.', 'Não foi possível salvar os ajustes de tela.', 'Не удалось сохранить настройки дисплея.'),
  p('Games now open on {name}.', '이제 게임이 {name}에서 열립니다.', 'ゲームは今後 {name} で開きます。', '游戏现在会在 {name} 上打开。', '遊戲現在會在 {name} 上開啟。', 'Spiele öffnen sich jetzt auf {name}.', 'Les jeux s’ouvrent maintenant sur {name}.', 'Los juegos se abren ahora en {name}.', 'Os jogos agora abrem em {name}.', 'Игры теперь открываются на {name}.'),
]);
