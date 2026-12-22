import { useTranslation } from 'react-i18next';
import type { ManualTopicId } from '../features/manual/manualTopics';
import { useManualText } from '../features/manual/useManualText';
import { useUiStore } from '../stores/uiStore';

/** Props of {@link HelpButton}. */
export type HelpButtonProps = {
  /** The manual topic it opens. */
  topic: ManualTopicId;
};

/**
 * A small question mark next to something that needs explaining. Its tooltip
 * is the topic's one-sentence summary; a click opens the manual there.
 */
export function HelpButton({ topic }: HelpButtonProps) {
  const { t } = useTranslation('manual');
  const { textOf } = useManualText();
  const openManual = useUiStore((s) => s.openManual);
  return (
    <button
      type="button"
      className="help-button"
      aria-label={t('help', { title: t(`topics.${topic}.title`) })}
      title={textOf ? t('helpTip', { summary: textOf(topic).summary }) : undefined}
      onClick={(event) => {
        // Help can sit inside a label, a table row or a <summary>; only open the manual.
        event.preventDefault();
        event.stopPropagation();
        openManual(topic);
      }}
    >
      ?
    </button>
  );
}
