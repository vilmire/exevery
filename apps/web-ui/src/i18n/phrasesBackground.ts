import type { PhraseEntry } from './types';

// The background of a game or app (app/backgroundSettings.ts).
const p = (en: string, ko: string, ja: string, hans: string, hant: string, de: string, fr: string, es: string, pt: string, ru: string): [string, PhraseEntry] =>
  [en, { en, ko, ja, 'zh-Hans': hans, 'zh-Hant': hant, de, fr, es, 'pt-BR': pt, ru }];

export const PHRASES_BACKGROUND: Record<string, PhraseEntry> = Object.fromEntries([
  p('Background', '배경', '背景', '背景', '背景', 'Hintergrund', 'Arrière-plan', 'Fondo', 'Plano de fundo', 'Фон'),
  p('Background picture', '배경 그림', '背景画像', '背景图片', '背景圖片', 'Hintergrundbild', 'Image d’arrière-plan', 'Imagen de fondo', 'Imagem de fundo', 'Фоновое изображение'),
  p('Automatic', '자동', '自動', '自动', '自動', 'Automatisch', 'Automatique', 'Automático', 'Automático', 'Автоматически'),
  p('Wide picture', '가로 그림', '横長の画像', '宽幅图片', '寬幅圖片', 'Breites Bild', 'Image large', 'Imagen ancha', 'Imagem larga', 'Широкое изображение'),
  p('Box art', '표지 그림', 'パッケージ画像', '封面图片', '封面圖片', 'Cover', 'Jaquette', 'Carátula', 'Capa', 'Обложка'),
  p('Your picture', '내 그림', '自分の画像', '你的图片', '你的圖片', 'Eigenes Bild', 'Votre image', 'Tu imagen', 'Sua imagem', 'Ваше изображение'),
  p('No background', '배경 없음', '背景なし', '无背景', '無背景', 'Kein Hintergrund', 'Aucun arrière-plan', 'Sin fondo', 'Sem plano de fundo', 'Без фона'),
  p('Left to right', '가로 위치', '左右の位置', '左右位置', '左右位置', 'Links bis rechts', 'De gauche à droite', 'De izquierda a derecha', 'Da esquerda para a direita', 'Слева направо'),
  p('Top to bottom', '세로 위치', '上下の位置', '上下位置', '上下位置', 'Oben bis unten', 'De haut en bas', 'De arriba abajo', 'De cima para baixo', 'Сверху вниз'),
  p('Darker', '어둡게', '暗くする', '调暗', '調暗', 'Dunkler', 'Plus sombre', 'Más oscuro', 'Mais escuro', 'Темнее'),
  p('Choose a picture…', '그림 선택…', '画像を選択…', '选择图片…', '選擇圖片…', 'Bild auswählen …', 'Choisir une image…', 'Elegir una imagen…', 'Escolher uma imagem…', 'Выбрать изображение…'),
  p('Reset background', '배경 초기화', '背景をリセット', '重置背景', '重設背景', 'Hintergrund zurücksetzen', 'Réinitialiser l’arrière-plan', 'Restablecer el fondo', 'Redefinir plano de fundo', 'Сбросить фон'),
  p('You can also drop a picture here, or drag the background to move it.',
    '그림을 여기에 끌어다 놓거나 배경을 끌어서 옮길 수도 있습니다.',
    '画像をここにドロップしたり、背景をドラッグして動かすこともできます。',
    '也可以将图片拖放到此处，或拖动背景来移动它。',
    '也可以將圖片拖放到此處，或拖動背景來移動它。',
    'Du kannst auch ein Bild hier ablegen oder den Hintergrund ziehen, um ihn zu verschieben.',
    'Vous pouvez aussi déposer une image ici ou faire glisser l’arrière-plan pour le déplacer.',
    'También puedes soltar una imagen aquí o arrastrar el fondo para moverlo.',
    'Você também pode soltar uma imagem aqui ou arrastar o plano de fundo para movê-lo.',
    'Можно также перетащить изображение сюда или сдвинуть фон мышью.'),
  p('Show pictures behind the details of games and apps', '게임과 앱의 상세 정보 뒤에 그림 표시', 'ゲームやアプリの詳細の背景に画像を表示', '在游戏和应用的详细信息后显示图片', '在遊戲和 App 的詳細資訊後顯示圖片', 'Bilder hinter den Details von Spielen und Apps anzeigen', 'Afficher des images derrière les détails des jeux et des apps', 'Mostrar imágenes detrás de los detalles de juegos y apps', 'Mostrar imagens atrás dos detalhes de jogos e apps', 'Показывать изображения за сведениями об играх и приложениях'),
  p('Each one’s own background can be changed in its details.', '각각의 배경은 상세 정보에서 바꿀 수 있습니다.', 'それぞれの背景は詳細画面で変更できます。', '可在各自的详细信息中更改其背景。', '可在各自的詳細資訊中更改其背景。', 'Der Hintergrund lässt sich jeweils in den Details ändern.', 'L’arrière-plan de chacun se change dans ses détails.', 'El fondo de cada uno se cambia en sus detalles.', 'O plano de fundo de cada um pode ser alterado nos detalhes.', 'Фон каждого можно изменить в его сведениях.'),
  p('Could not save the background.', '배경을 저장하지 못했습니다.', '背景を保存できませんでした。', '无法保存背景。', '無法儲存背景。', 'Der Hintergrund konnte nicht gespeichert werden.', 'Impossible d’enregistrer l’arrière-plan.', 'No se pudo guardar el fondo.', 'Não foi possível salvar o plano de fundo.', 'Не удалось сохранить фон.'),
  p('This file is not a picture Exevery can read.', 'Exevery가 읽을 수 있는 그림 파일이 아닙니다.', 'このファイルは Exevery が読み取れる画像ではありません。', '此文件不是 Exevery 可读取的图片。', '此檔案不是 Exevery 可讀取的圖片。', 'Diese Datei ist kein Bild, das Exevery lesen kann.', 'Ce fichier n’est pas une image lisible par Exevery.', 'Este archivo no es una imagen que Exevery pueda leer.', 'Este arquivo não é uma imagem que o Exevery consiga ler.', 'Exevery не может прочитать этот файл как изображение.'),
  p('This picture is too large. Choose one of up to 64 MB.', '그림이 너무 큽니다. 64MB 이하의 그림을 선택하세요.', '画像が大きすぎます。64 MB 以下の画像を選んでください。', '图片太大。请选择不超过 64 MB 的图片。', '圖片太大。請選擇不超過 64 MB 的圖片。', 'Dieses Bild ist zu groß. Wähle eines mit höchstens 64 MB.', 'Cette image est trop volumineuse. Choisissez-en une de 64 Mo maximum.', 'Esta imagen es demasiado grande. Elige una de hasta 64 MB.', 'Esta imagem é muito grande. Escolha uma de até 64 MB.', 'Изображение слишком большое. Выберите файл до 64 МБ.'),
  p('This picture is too small. Choose one at least 640 pixels wide.', '그림이 너무 작습니다. 가로 640픽셀 이상의 그림을 선택하세요.', '画像が小さすぎます。幅 640 ピクセル以上の画像を選んでください。', '图片太小。请选择宽度至少为 640 像素的图片。', '圖片太小。請選擇寬度至少為 640 像素的圖片。', 'Dieses Bild ist zu klein. Wähle eines mit mindestens 640 Pixel Breite.', 'Cette image est trop petite. Choisissez-en une d’au moins 640 pixels de large.', 'Esta imagen es demasiado pequeña. Elige una de al menos 640 píxeles de ancho.', 'Esta imagem é muito pequena. Escolha uma com pelo menos 640 pixels de largura.', 'Изображение слишком маленькое. Выберите шириной не менее 640 пикселей.'),
]);
