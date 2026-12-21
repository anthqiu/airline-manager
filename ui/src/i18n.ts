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
] as const;

/** Local storage key of the player's language choice. */
const LANGUAGE_STORAGE_KEY = 'airline-manager.language';

/**
 * Picks the language to start in: the player's saved choice, else the
 * operating system's preferred language, else English.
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
  return navigator.language.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en';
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
