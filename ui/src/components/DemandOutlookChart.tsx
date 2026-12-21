import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import type { DemandOutlookMonth } from '../bindings/DemandOutlookMonth';
import { useLocale } from '../hooks/useLocale';
import { formatCount } from '../utils/format';
import { EChart } from './EChart';
import { forecastOption } from './chartOptions';

/** Props of {@link DemandOutlookChart}. */
export type DemandOutlookChartProps = {
  /** Expected demand month by month, from the core. */
  outlook: DemandOutlookMonth[];
  /** Height in CSS pixels. */
  height?: number;
};

/**
 * Charts the expected market demand of a route over the coming months:
 * season, growth and the economy forecast, with the likely range shaded.
 */
export function DemandOutlookChart({ outlook, height = 180 }: DemandOutlookChartProps) {
  const { t } = useTranslation('common');
  const locale = useLocale();
  const option = useMemo(
    () =>
      forecastOption(
        [],
        outlook.map((m) => t('shortDate', m.date)),
        [
          {
            name: t('demandOutlook.total'),
            history: [],
            expected: outlook.map((m) => m.expected),
            low: outlook.map((m) => m.low),
            high: outlook.map((m) => m.high),
          },
          {
            name: t('demandOutlook.business'),
            history: [],
            expected: outlook.map((m) => m.business),
            low: outlook.map((m) => m.business),
            high: outlook.map((m) => m.business),
          },
        ],
        (value) => formatCount(Math.round(value), locale),
      ),
    [outlook, t, locale],
  );
  if (outlook.length === 0) {
    return null;
  }
  return (
    <>
      <EChart option={option} height={height} label={t('demandOutlook.title')} />
      <p className="hint">{t('demandOutlook.hint')}</p>
    </>
  );
}
