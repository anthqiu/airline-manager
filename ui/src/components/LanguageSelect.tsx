import { useTranslation } from 'react-i18next';
import { LANGUAGES, setLanguage } from '../i18n';

/** Props of {@link LanguageSelect}. */
export type LanguageSelectProps = {
  /** Extra class name for placement. */
  className?: string;
};

/**
 * A drop-down that switches the interface language. Each language is listed
 * by its own name so a player can find theirs whatever is shown now. The
 * choice is remembered for the next start.
 */
export function LanguageSelect({ className }: LanguageSelectProps) {
  const { t, i18n } = useTranslation();
  return (
    <select
      className={['language-select', className].filter(Boolean).join(' ')}
      aria-label={t('language')}
      title={t('language')}
      value={i18n.language}
      onChange={(event) => setLanguage(event.target.value)}
    >
      {LANGUAGES.map((language) => (
        <option key={language.code} value={language.code}>
          {language.name}
        </option>
      ))}
    </select>
  );
}
