import i18n, { type Resource } from 'i18next';
import { initReactI18next } from 'react-i18next';

/** Every bundled translation file, keyed by path, e.g. `./locales/en/fleet.json`. */
const LOCALE_FILES = import.meta.glob<Record<string, unknown>>('./locales/*/*.json', {
  eager: true,
  import: 'default',
});

/**
 * Builds the i18next resources from the bundled files: one namespace per file.
 *
 * @returns Resources keyed by language, then namespace.
 */
function buildResources(): Resource {
  const resources: Resource = {};
  for (const [path, content] of Object.entries(LOCALE_FILES)) {
    const match = /\.\/locales\/([^/]+)\/([^/]+)\.json$/.exec(path);
    if (match) {
      const [, language, namespace] = match;
      resources[language] = { ...resources[language], [namespace]: content };
    }
  }
  return resources;
}

/** Languages the interface is translated into, each named in itself. */
export const LANGUAGES = [
  { code: 'en', name: 'English' },
  { code: 'zh-CN', name: '简体中文' },
  { code: 'zh-TW', name: '繁體中文' },
  { code: 'es', name: 'Español' },
  { code: 'de', name: 'Deutsch' },
  { code: 'fr', name: 'Français' },
  { code: 'ja', name: '日本語' },
  { code: 'ko', name: '한국어' },
] as const;

/** Local storage key of the player's language choice. */
const LANGUAGE_STORAGE_KEY = 'airline-manager.language';

/**
 * Finds the interface language for one of the system's language tags.
 *
 * Chinese is matched by script: an explicit `Hans` or `Hant` decides, else
 * Taiwan, Hong Kong and Macao read Traditional Chinese. Other languages match
 * whatever their region.
 *
 * @param tag - A BCP 47 language tag, e.g. `fr-CA` or `zh-Hant-HK`.
 * @returns A code from {@link LANGUAGES}, or `null` when there is no translation.
 */
export function matchLanguage(tag: string): string | null {
  const [language, ...subtags] = tag.toLowerCase().split('-');
  if (language === 'zh') {
    if (subtags.includes('hans')) {
      return 'zh-CN';
    }
    const isTraditional = subtags.some((subtag) => ['hant', 'tw', 'hk', 'mo'].includes(subtag));
    return isTraditional ? 'zh-TW' : 'zh-CN';
  }
  return LANGUAGES.find((l) => l.code === language)?.code ?? null;
}

/**
 * Picks the language to start in: the player's saved choice, else the first of
 * the operating system's preferred languages with a translation, else English.
 *
 * @returns A code from {@link LANGUAGES}.
 */
function initialLanguage(): string {
  let saved: string | null = null;
  try {
    saved = window.localStorage.getItem(LANGUAGE_STORAGE_KEY);
  } catch {
    // Storage can be unavailable (private mode, sandbox); fall back to the system language.
  }
  if (saved && LANGUAGES.some((l) => l.code === saved)) {
    return saved;
  }
  for (const tag of navigator.languages) {
    const match = matchLanguage(tag);
    if (match) {
      return match;
    }
  }
  return 'en';
}

/**
 * Switches the interface language and remembers the choice.
 *
 * @param code - A code from {@link LANGUAGES}.
 */
export function setLanguage(code: string): void {
  try {
    window.localStorage.setItem(LANGUAGE_STORAGE_KEY, code);
  } catch {
    // Not remembered when storage is unavailable; the switch still applies.
  }
  void i18n.changeLanguage(code);
}

/** Initialises i18next with the bundled translations in {@link initialLanguage}. */
void i18n.use(initReactI18next).init({
  resources: buildResources(),
  lng: initialLanguage(),
  fallbackLng: 'en',
  defaultNS: 'common',
  interpolation: { escapeValue: false },
});

export default i18n;
