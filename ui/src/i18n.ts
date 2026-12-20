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

/**
 * Initialises i18next with the bundled translations.
 *
 * @remarks
 * The language follows the operating system's preferred language and falls
 * back to English. A language setting will be added with the options screen.
 */
void i18n.use(initReactI18next).init({
  resources: buildResources(),
  lng: navigator.language.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en',
  fallbackLng: 'en',
  defaultNS: 'common',
  interpolation: { escapeValue: false },
});

export default i18n;
