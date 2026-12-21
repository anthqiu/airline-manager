import { useTranslation } from 'react-i18next';
import type { FareGroupReport } from '../../bindings/FareGroupReport';
import { useLocale } from '../../hooks/useLocale';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';

/** Props of {@link FareGroupTable}. */
export type FareGroupTableProps = {
  /** Last month's results of each fare factor, lowest first. */
  groups: FareGroupReport[];
};

/**
 * Shows what the flights of each fare factor on a route sold last month:
 * seats, passengers, load factor and ticket revenue. Only routes whose
 * configurations sell at different factors have groups.
 */
export function FareGroupTable({ groups }: FareGroupTableProps) {
  const { t } = useTranslation('routes');
  const locale = useLocale();
  return (
    <table className="pnl-table ticket-sales">
      <thead>
        <tr>
          <th>{t('fareGroups.factor')}</th>
          <th className="numeric">{t('fareGroups.departures')}</th>
          <th className="numeric">{t('fareGroups.seats')}</th>
          <th className="numeric">{t('fareGroups.boarded')}</th>
          <th className="numeric">{t('fareGroups.loadFactor')}</th>
          <th className="numeric">{t('fareGroups.revenue')}</th>
        </tr>
      </thead>
      <tbody>
        {groups.map((g) => (
          <tr key={g.fareFactorBp}>
            <td>{formatPercentBp(g.fareFactorBp, locale, 0)}</td>
            <td className="numeric">{formatCount(g.departures, locale)}</td>
            <td className="numeric">{formatCount(g.seats, locale)}</td>
            <td className="numeric">{formatCount(g.boarded, locale)}</td>
            <td className="numeric">
              {g.seats > 0
                ? formatPercentBp(Math.round((g.boarded / g.seats) * 10000), locale, 0)
                : '-'}
            </td>
            <td className="numeric">{formatMoney(g.ticketRevenueCents, locale, true)}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}
