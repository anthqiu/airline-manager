import { useTranslation } from 'react-i18next';

/**
 * Returns the BCP 47 locale of the current UI language, for number formatting.
 */
export function useLocale(): string {
  const { i18n } = useTranslation();
  return i18n.language;
}
