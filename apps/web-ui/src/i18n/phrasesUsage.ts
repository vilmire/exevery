import type { PhraseEntry } from './types';

// Answers to a question the app asks once.
export const PHRASES_USAGE: Record<string, PhraseEntry> = {
  "Share": {
    en: "Share", ko: "공유", ja: "共有", "zh-Hans": "共享", "zh-Hant": "分享", de: "Teilen",
    fr: "Partager", es: "Compartir", "pt-BR": "Compartilhar", ru: "Отправлять",
  },
  "Not now": {
    en: "Not now", ko: "나중에", ja: "今はしない", "zh-Hans": "暂不", "zh-Hant": "暫不", de: "Nicht jetzt",
    fr: "Pas maintenant", es: "Ahora no", "pt-BR": "Agora não", ru: "Не сейчас",
  },
  "Your choice could not be saved.": {
    en: "Your choice could not be saved.", ko: "선택을 저장하지 못했습니다.", ja: "選択を保存できませんでした。",
    "zh-Hans": "无法保存你的选择。", "zh-Hant": "無法儲存你的選擇。", de: "Ihre Auswahl konnte nicht gespeichert werden.",
    fr: "Votre choix n’a pas pu être enregistré.", es: "No se pudo guardar tu elección.",
    "pt-BR": "Não foi possível salvar sua escolha.", ru: "Не удалось сохранить выбор.",
  },
};
