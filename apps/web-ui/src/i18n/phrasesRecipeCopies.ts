import { PHRASES_RECIPE_LIBRARY } from './phrasesRecipeLibrary';
import type { PhraseEntry } from './types';

export const PHRASES_RECIPE_COPIES: Record<string, PhraseEntry> = {
  ...PHRASES_RECIPE_LIBRARY,
  'Use this recipe to save it and review the installation. Nothing installs without your confirmation.': {
    en: 'Use this recipe to save it and review the installation. Nothing installs without your confirmation.',
    ko: '이 레시피를 사용하면 내 레시피에 저장되고 설치 화면이 열립니다. 직접 확인한 뒤에만 설치가 시작됩니다.',
    ja: 'このレシピを使うと保存され、インストール内容を確認できます。確認するまでインストールは始まりません。',
    'zh-Hans': '使用此配方会将其保存并打开安装预览。确认后才会开始安装。',
    'zh-Hant': '使用此配方會將其儲存並開啟安裝預覽。確認後才會開始安裝。',
    de: 'Verwende dieses Rezept, um es zu speichern und die Installation zu prüfen. Sie beginnt erst nach deiner Bestätigung.',
    fr: 'Utilisez cette recette pour l’enregistrer et vérifier l’installation. Rien ne sera installé sans votre confirmation.',
    es: 'Usa esta receta para guardarla y revisar la instalación. No se instalará nada sin tu confirmación.',
    'pt-BR': 'Use esta receita para salvá-la e revisar a instalação. Nada será instalado sem sua confirmação.',
    ru: 'Используйте рецепт, чтобы сохранить его и проверить параметры установки. Установка начнётся только после подтверждения.',
  },
  'Invalid installation recipe.': {
    en: 'Invalid installation recipe.', ko: '설치 레시피가 올바르지 않습니다.', ja: 'インストールレシピが無効です。',
    'zh-Hans': '安装配方无效。', 'zh-Hant': '安裝配方無效。', de: 'Ungültiges Installationsrezept.',
    fr: 'La recette d’installation est invalide.', es: 'La receta de instalación no es válida.',
    'pt-BR': 'A receita de instalação é inválida.', ru: 'Недопустимый рецепт установки.',
  },
  'Could not save the installation recipe.': {
    en: 'Could not save the installation recipe.', ko: '설치 레시피를 저장하지 못했습니다.', ja: 'インストールレシピを保存できませんでした。',
    'zh-Hans': '无法保存安装配方。', 'zh-Hant': '無法儲存安裝配方。', de: 'Das Installationsrezept konnte nicht gespeichert werden.',
    fr: 'Impossible d’enregistrer la recette d’installation.', es: 'No se pudo guardar la receta de instalación.',
    'pt-BR': 'Não foi possível salvar a receita de instalação.', ru: 'Не удалось сохранить рецепт установки.',
  },
  'Recipe at installation': {
    en: 'Recipe at installation', ko: '설치 당시 레시피', ja: 'インストール時のレシピ',
    'zh-Hans': '安装时的配方', 'zh-Hant': '安裝時的配方', de: 'Rezept bei der Installation',
    fr: 'Recette utilisée à l’installation', es: 'Receta usada en la instalación',
    'pt-BR': 'Receita usada na instalação', ru: 'Рецепт на момент установки',
  },
  'Original Luau source': {
    en: 'Original Luau source', ko: '작성한 Luau 원본', ja: '元の Luau ソース',
    'zh-Hans': '原始 Luau 源码', 'zh-Hant': '原始 Luau 原始碼', de: 'Ursprünglicher Luau-Quelltext',
    fr: 'Code source Luau original', es: 'Código Luau original',
    'pt-BR': 'Código Luau original', ru: 'Исходный код Luau',
  },
  "Choose a game or app": {
    "en": "Choose a game or app",
    "ko": "게임 또는 앱 선택",
    "ja": "ゲームまたはアプリを選択",
    "zh-Hans": "选择游戏或应用",
    "zh-Hant": "選擇遊戲或 App",
    "de": "Spiel oder App auswählen",
    "fr": "Choisir un jeu ou une app",
    "es": "Elegir juego o app",
    "pt-BR": "Escolher jogo ou app",
    "ru": "Выбрать игру или приложение"
  },
  "Recipe type": {
    "en": "Recipe type",
    "ko": "레시피 유형",
    "ja": "レシピの種類",
    "zh-Hans": "配方类型",
    "zh-Hant": "配方類型",
    "de": "Rezepttyp",
    "fr": "Type de recette",
    "es": "Tipo de receta",
    "pt-BR": "Tipo de receita",
    "ru": "Тип рецепта"
  },
  "Installation recipes": {
    "en": "Installation recipes",
    "ko": "설치 레시피",
    "ja": "インストールレシピ",
    "zh-Hans": "安装配方",
    "zh-Hant": "安裝配方",
    "de": "Installationsrezepte",
    "fr": "Recettes d’installation",
    "es": "Recetas de instalación",
    "pt-BR": "Receitas de instalação",
    "ru": "Рецепты установки"
  },
  "Choose what to keep. Nothing will be installed or applied.": {
    "en": "Choose what to keep. Nothing will be installed or applied.",
    "ko": "저장할 항목을 선택하세요. 설치하거나 설정에 적용하지 않습니다.",
    "ja": "保存する項目を選んでください。インストールや設定の適用は行いません。",
    "zh-Hans": "请选择要保存的项目。不会安装程序或应用设置。",
    "zh-Hant": "請選擇要儲存的項目。不會安裝程式或套用設定。",
    "de": "Wähle aus, was du speichern möchtest. Nichts wird installiert oder angewendet.",
    "fr": "Choisissez les éléments à conserver. Rien ne sera installé ou appliqué.",
    "es": "Elige qué guardar. No se instalará ni aplicará nada.",
    "pt-BR": "Escolha o que salvar. Nada será instalado ou aplicado.",
    "ru": "Выберите, что сохранить. Установка и применение настроек не выполняются."
  },
};
