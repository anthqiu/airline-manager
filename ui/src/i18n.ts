import i18n from 'i18next';
import { initReactI18next } from 'react-i18next';
import en from './locales/en/common.json';
import zhCN from './locales/zh-CN/common.json';

/**
 * Initialises i18next with the bundled translations.
 *
 * @remarks
 * The language follows the operating system's preferred language and falls
 * back to English. A language setting will be added with the options screen.
 */
void i18n.use(initReactI18next).init({
  resources: {
    en: { common: en },
    'zh-CN': { common: zhCN },
  },
  lng: navigator.language.toLowerCase().startsWith('zh') ? 'zh-CN' : 'en',
  fallbackLng: 'en',
  defaultNS: 'common',
  interpolation: { escapeValue: false },
});

export default i18n;
