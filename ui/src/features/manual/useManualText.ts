import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { useManualFacts } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import type { ManualTopicId } from './manualTopics';
import { manualValues } from './manualValues';

/** The text of one manual topic, with the rule figures filled in. */
export type ManualText = {
  /** Heading. */
  title: string;
  /** One sentence, shown as a tooltip and as the lead of the topic. */
  summary: string;
  /** Paragraphs; one that starts with `- ` is a list item. */
  body: string[];
};

/**
 * Reads manual topics in the current language.
 *
 * @returns `textOf`, or `null` while the rule figures load, and the
 * formatted figures for other texts that quote them.
 */
export function useManualText(): {
  textOf: ((topic: ManualTopicId) => ManualText) | null;
  values: Record<string, string> | null;
} {
  const { t } = useTranslation('manual');
  const locale = useLocale();
  const facts = useManualFacts().data;
  return useMemo(() => {
    if (!facts) {
      return { textOf: null, values: null };
    }
    const values = manualValues(facts, t, locale);
    return {
      values,
      textOf: (topic: ManualTopicId) => ({
        title: t(`topics.${topic}.title`),
        summary: t(`topics.${topic}.summary`, values),
        body: t(`topics.${topic}.body`, { ...values, returnObjects: true }) as string[],
      }),
    };
  }, [facts, t, locale]);
}
