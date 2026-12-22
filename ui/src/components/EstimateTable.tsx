import { useTranslation } from 'react-i18next';
import type { ChangeEstimate } from '../bindings/ChangeEstimate';
import { useLocale } from '../hooks/useLocale';
import { formatCount, formatMoney, formatPercentBp } from '../utils/format';
import { HelpButton } from './HelpButton';

/** Props of {@link EstimateTable}. */
export type EstimateTableProps = {
  /** The estimate, or `undefined` while the first one loads. */
  estimate: ChangeEstimate | undefined;
  /** Whether a newer estimate is loading (the old one is dimmed). */
  isUpdating?: boolean;
};

/**
 * Shows next month's expected route and airline results before and after a
 * change, as computed by the core.
 */
export function EstimateTable({ estimate, isUpdating = false }: EstimateTableProps) {
  const { t } = useTranslation();
  const locale = useLocale();
  if (!estimate) {
    return <p className="hint">{t('estimate.loading')}</p>;
  }
  const { routeBefore, routeAfter, airlineBefore, airlineAfter } = estimate;
  const money = (cents: number | undefined) =>
    cents === undefined ? '–' : formatMoney(cents, locale, true);
  const rows: [string, string, string][] = [
    [
      t('estimate.passengers'),
      routeBefore ? formatCount(routeBefore.passengers, locale) : '–',
      routeAfter ? formatCount(routeAfter.passengers, locale) : '–',
    ],
    [
      t('estimate.loadFactor'),
      routeBefore ? formatPercentBp(routeBefore.loadFactorBp, locale) : '–',
      routeAfter ? formatPercentBp(routeAfter.loadFactorBp, locale) : '–',
    ],
    [t('estimate.revenue'), money(routeBefore?.revenueCents), money(routeAfter?.revenueCents)],
    [t('estimate.routeProfit'), money(routeBefore?.profitCents), money(routeAfter?.profitCents)],
    [
      t('estimate.airlineProfit'),
      money(airlineBefore.profitCents),
      money(airlineAfter.profitCents),
    ],
  ];
  return (
    <table className={isUpdating ? 'estimate-table updating' : 'estimate-table'}>
      <caption>
        {t('estimate.caption')} <HelpButton topic="estimates" />
      </caption>
      <thead>
        <tr>
          <th />
          <th className="numeric">{t('estimate.now')}</th>
          <th className="numeric">{t('estimate.after')}</th>
        </tr>
      </thead>
      <tbody>
        {rows.map(([label, before, after]) => (
          <tr key={label}>
            <th scope="row">{label}</th>
            <td className="numeric">{before}</td>
            <td className="numeric">{after}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
