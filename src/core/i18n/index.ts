import i18n from "i18next";
import { initReactI18next } from "react-i18next";
import enUS from "./en-US.json";
import zhCN from "./zh-CN.json";
import zhTW from "./zh-TW.json";

export type SupportedLocale = "zh-TW" | "zh-CN" | "en-US";
const STORAGE_KEY = "openloom-locale";

export function detectSystemLocale(): SupportedLocale {
  if (typeof navigator === "undefined") {
    return "en-US";
  }
  const lang = (navigator.language || "").toLowerCase();
  if (lang.startsWith("zh-tw") || lang.startsWith("zh-hk") || lang.includes("hant")) {
    return "zh-TW";
  }
  if (lang.startsWith("zh")) {
    return "zh-CN";
  }
  return "en-US";
}

function getInitialLocale(): SupportedLocale {
  if (typeof window === "undefined") {
    return "en-US";
  }
  const saved = window.localStorage.getItem(STORAGE_KEY);
  if (saved === "zh-TW" || saved === "zh-CN" || saved === "en-US") {
    return saved;
  }
  return detectSystemLocale();
}

export function setLocale(locale: SupportedLocale): void {
  void i18n.changeLanguage(locale);
  if (typeof window !== "undefined") {
    window.localStorage.setItem(STORAGE_KEY, locale);
  }
}

void i18n.use(initReactI18next).init({
  resources: {
    "en-US": { translation: enUS },
    "zh-CN": { translation: zhCN },
    "zh-TW": { translation: zhTW },
  },
  lng: getInitialLocale(),
  fallbackLng: "en-US",
  interpolation: {
    escapeValue: false,
  },
});

export default i18n;
