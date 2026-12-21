import { useTranslation } from 'react-i18next';
import type { TicketSales } from '../bindings/TicketSales';
import { useLocale } from '../hooks/useLocale';
import { formatCount, formatMoney, formatPercentBp } from '../utils/format';

/** Props of {@link TicketSalesTable}. */
export type TicketSalesTableProps = {
  /** Sales per cabin and bucket, in the core's order. */
  rows: TicketSales[];
};

/**
 * Shows how many tickets each fare bucket of each cabin sold, the bucket's
 * share of its cabin, the average fare and the revenue. Cabins that sold
 * nothing are left out.
 */
export function TicketSalesTable({ rows }: TicketSalesTableProps) {
  const { t } = useTranslation('common');
  const locale = useLocale();
  const cabinTotal = (cls: TicketSales['class']) =>
    rows.filter((r) => r.class === cls).reduce((sum, r) => sum + r.sold, 0);
  const shown = rows.filter((r) => cabinTotal(r.class) > 0);
  if (shown.length === 0) {
    return <p className="hint">{t('ticketSales.none')}</p>;
  }
  return (
    <table className="pnl-table ticket-sales">
      <thead>
        <tr>
          <th>{t('ticketSales.cabin')}</th>
          <th>{t('ticketSales.bucket')}</th>
          <th className="numeric">{t('ticketSales.sold')}</th>
          <th className="numeric">{t('ticketSales.share')}</th>
          <th className="numeric">{t('ticketSales.averageFare')}</th>
          <th className="numeric">{t('ticketSales.revenue')}</th>
        </tr>
      </thead>
      <tbody>
        {shown.map((r, i) => {
          const total = cabinTotal(r.class);
          const isFirstOfCabin = i === 0 || shown[i - 1].class !== r.class;
          return (
            <tr key={`${r.class}-${r.bucket}`}>
              {isFirstOfCabin && (
                <th scope="row" rowSpan={shown.filter((x) => x.class === r.class).length}>
                  {t(`cabin.${r.class}`)}
                </th>
              )}
              <td>{t(`fareBucket.${r.bucket}`)}</td>
              <td className="numeric">{formatCount(r.sold, locale)}</td>
              <td className="numeric">
                {formatPercentBp(Math.round((r.sold / total) * 10000), locale, 0)}
              </td>
              <td className="numeric">
                {r.sold > 0 ? formatMoney(Math.round(r.revenueCents / r.sold), locale) : '-'}
              </td>
              <td className="numeric">{formatMoney(r.revenueCents, locale, true)}</td>
            </tr>
          );
        })}
      </tbody>
    </table>
  );
}
