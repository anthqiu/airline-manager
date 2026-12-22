import { createColumnHelper } from '@tanstack/react-table';
import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirlineId } from '../../bindings/AirlineId';
import type { CompetitorRow } from '../../bindings/CompetitorRow';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { DataTable } from '../../components/DataTable';
import { useCompetitors, usePending, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { CompetitorDetailPanel } from './CompetitorDetailPanel';

const column = createColumnHelper<CompetitorRow>();

/**
 * Every airline in the game: the player's first, then the AI airlines by
 * last month's revenue, and the failed AI airlines listed for sale, which
 * the player can buy. Clicking an airline opens its routes and fleet below
 * the table.
 */
export function CompetitorsScreen() {
  const { t } = useTranslation('competitors');
  const locale = useLocale();
  const competitors = useCompetitors();
  const [selected, setSelected] = useState<AirlineId | null>(null);

  const columns = useMemo(
    () => [
      column.accessor('name', {
        header: t('columns.name'),
        cell: (info) => (
          <>
            {info.getValue()}
            {info.row.original.isSelf && <span className="chip">{t('you')}</span>}
          </>
        ),
      }),
      column.accessor((r) => r.profile ?? '', {
        id: 'profile',
        header: t('columns.profile'),
        cell: (info) => (info.getValue() ? t(`profile.${info.getValue()}`) : '–'),
      }),
      column.accessor((r) => `${r.hubCode} · ${r.hubCity}`, {
        id: 'hub',
        header: t('columns.hub'),
      }),
      column.accessor('routes', {
        header: t('columns.routes'),
        meta: { isNumeric: true },
      }),
      column.accessor('aircraft', {
        header: t('columns.aircraft'),
        meta: { isNumeric: true },
      }),
      column.accessor('passengers', {
        header: t('columns.passengers'),
        cell: (info) => formatCount(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      column.accessor('revenueCents', {
        header: t('columns.revenue'),
        cell: (info) => formatMoney(info.getValue(), locale, true),
        meta: { isNumeric: true },
      }),
      column.accessor('profitCents', {
        header: t('columns.profit'),
        cell: (info) => (
          <span className={info.getValue() < 0 ? 'tone-negative' : undefined}>
            {formatMoney(info.getValue(), locale, true)}
          </span>
        ),
        meta: { isNumeric: true },
      }),
      column.accessor('loadFactorBp', {
        header: t('columns.loadFactor'),
        cell: (info) => formatPercentBp(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      column.accessor('brandScore', {
        header: t('columns.brand'),
        cell: (info) => formatPercentBp(info.getValue() * 10, locale, 0),
        meta: { isNumeric: true },
      }),
    ],
    [t, locale],
  );

  if (competitors.isError) {
    return <div className="status">{errorMessage(competitors.error)}</div>;
  }
  if (!competitors.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const flying = competitors.data.filter(
    (c) => c.status.kind !== 'gone' && c.status.kind !== 'for_sale',
  );
  const forSale = competitors.data.filter((c) => c.status.kind === 'for_sale');
  const self = competitors.data.find((c) => c.isSelf);
  return (
    <section className="page">
      <header className="screen-header">
        <h1>
          {t('title')} <HelpButton topic="competitors" />
        </h1>
      </header>
      <DataTable
        label={t('title')}
        columns={columns}
        data={flying}
        getRowId={(r) => String(r.airline)}
        onRowClick={(r) => setSelected(r.airline === selected ? null : r.airline)}
        selectedRowId={selected === null ? null : String(selected)}
        emptyText={t('empty')}
      />
      <p className="hint">{t('openHint')}</p>
      {selected !== null && (
        <CompetitorDetailPanel airline={selected} onClose={() => setSelected(null)} />
      )}
      <h2>{t('forSale.title')}</h2>
      <p className="hint">{t('forSale.hint')}</p>
      {forSale.length === 0 ? (
        <p className="empty">{t('forSale.empty')}</p>
      ) : (
        <ul className="sale-list">
          {forSale.map((row) => (
            <SaleCard key={row.airline} row={row} buyer={self?.airline ?? 0} />
          ))}
        </ul>
      )}
    </section>
  );
}

/** A failed AI airline for sale, with its terms and a button to buy it. */
function SaleCard({ row, buyer }: { row: CompetitorRow; buyer: number }) {
  const { t } = useTranslation('competitors');
  const locale = useLocale();
  const submit = useSubmitCommand();
  const pending = usePending();
  if (row.status.kind !== 'for_sale') {
    return null;
  }
  const sale = row.status;
  const isQueued = (pending.data?.commands ?? []).some(
    (p) => p.command.type === 'buy_airline' && p.command.target === row.airline,
  );
  return (
    <li className="sale-card">
      <h3>{row.name}</h3>
      <dl className="stats">
        <dt>{t('forSale.hub')}</dt>
        <dd>{`${row.hubCode} · ${row.hubCity}`}</dd>
        <dt>{t('forSale.price')}</dt>
        <dd>{formatMoney(sale.price_cents, locale)}</dd>
        <dt>{t('forSale.debt')}</dt>
        <dd>{formatMoney(sale.assumed_debt_cents, locale)}</dd>
        <dt>{t('forSale.fleet')}</dt>
        <dd>{formatCount(row.aircraft, locale)}</dd>
        <dt>{t('forSale.routes')}</dt>
        <dd>{formatCount(sale.routes, locale)}</dd>
        <dt>{t('forSale.until')}</dt>
        <dd>{t('common:shortDate', sale.until)}</dd>
      </dl>
      {submit.isError && <ErrorNote error={submit.error} />}
      <button
        type="button"
        className="primary"
        disabled={!sale.can_buy || isQueued || submit.isPending}
        title={sale.can_buy ? undefined : t('forSale.tooExpensive')}
        onClick={() => submit.mutate({ type: 'buy_airline', airline: buyer, target: row.airline })}
      >
        {isQueued ? t('forSale.queued') : t('forSale.buy')}
      </button>
    </li>
  );
}
