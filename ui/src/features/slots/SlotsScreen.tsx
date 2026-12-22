import { createColumnHelper } from '@tanstack/react-table';
import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { SlotRow } from '../../bindings/SlotRow';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { DataTable } from '../../components/DataTable';
import { useCompetitors, useSlotOverview, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatPercentBp } from '../../utils/format';

const column = createColumnHelper<SlotRow>();

/** Weekly slots a new request asks for unless the player types another number. */
const DEFAULT_REQUEST_MOVEMENTS = 14;

/**
 * The player's slots at coordinated airports: what is held, scheduled and
 * used this season, the free pool, and requests for the next season.
 */
export function SlotsScreen() {
  const { t } = useTranslation('slots');
  const locale = useLocale();
  const overview = useSlotOverview();
  const competitors = useCompetitors();
  const [isShowingAll, setShowingAll] = useState(false);
  const player = competitors.data?.find((c) => c.isSelf)?.airline;

  const columns = useMemo(
    () => [
      column.accessor((r) => `${r.code} · ${r.city}`, {
        id: 'airport',
        header: t('columns.airport'),
        cell: (info) => (
          <>
            {info.getValue()}
            {info.row.original.isNewEntrant && <span className="chip">{t('newEntrant')}</span>}
          </>
        ),
      }),
      column.accessor('rank', { header: t('columns.rank'), meta: { isNumeric: true } }),
      column.accessor('held', {
        header: t('columns.held'),
        cell: (info) => formatCount(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      column.accessor('needed', {
        header: t('columns.needed'),
        cell: (info) => formatCount(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      column.accessor((r) => r.useBp ?? -1, {
        id: 'use',
        header: t('columns.use'),
        cell: (info) => {
          const row = info.row.original;
          if (row.useBp === null) {
            return '–';
          }
          return (
            <span className={row.isAtRisk ? 'tone-negative' : undefined}>
              {formatPercentBp(row.useBp, locale, 0)}
              {row.isAtRisk && <span className="chip chip-warning">{t('atRisk')}</span>}
            </span>
          );
        },
        meta: { isNumeric: true },
      }),
      column.accessor('pool', {
        header: t('columns.pool'),
        cell: (info) => formatCount(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      column.accessor('requested', {
        header: t('columns.requested'),
        cell: (info) => (info.getValue() > 0 ? formatCount(info.getValue(), locale) : '–'),
        meta: { isNumeric: true },
      }),
      column.display({
        id: 'request',
        header: t('columns.request'),
        cell: (info) =>
          player === undefined ? null : <SlotActions row={info.row.original} airline={player} />,
      }),
    ],
    [t, locale, player],
  );

  if (overview.isError) {
    return <div className="status">{errorMessage(overview.error)}</div>;
  }
  if (!overview.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const data = overview.data;
  const mine = data.airports.filter((r) => r.held > 0 || r.needed > 0 || r.requested > 0);
  const rows = isShowingAll ? data.airports : mine;
  return (
    <section className="page">
      <header className="screen-header">
        <h1>
          {t('title')} <HelpButton topic="slots" />
        </h1>
      </header>
      {!data.isEnabled ? (
        <p className="empty">{t('disabled')}</p>
      ) : (
        <>
          <p className="hint">{t('intro')}</p>
          <p className="slot-season">
            <strong>{t(`season.${data.season.kind}`)}</strong>
            {' · '}
            {t('season.ends', {
              date: t('common:shortDate', data.season.lastMonth),
              threshold: formatPercentBp(data.useThresholdBp, locale, 0),
            })}
          </p>
          <label className="slot-show-all">
            <input
              type="checkbox"
              checked={isShowingAll}
              onChange={(e) => setShowingAll(e.target.checked)}
            />
            {t('showAll')}
          </label>
          <DataTable
            label={t('title')}
            columns={columns}
            data={rows}
            getRowId={(r) => String(r.airport)}
            emptyText={t('empty')}
          />
          <p className="hint">{t('hint', { count: data.newEntrantMaxMovements })}</p>
        </>
      )}
    </section>
  );
}

/** Props of {@link SlotActions}. */
type SlotActionsProps = {
  /** The airport's row. */
  row: SlotRow;
  /** The player's airline. */
  airline: number;
};

/** Request (or cancel a request) for next season, and return unused slots. */
function SlotActions({ row, airline }: SlotActionsProps) {
  const { t } = useTranslation('slots');
  const submit = useSubmitCommand();
  const [movements, setMovements] = useState(DEFAULT_REQUEST_MOVEMENTS);
  const unused = row.held - row.needed;
  return (
    <div className="slot-actions">
      <input
        type="number"
        min={1}
        step={1}
        value={movements}
        aria-label={t('requestLabel', { airport: row.code })}
        onChange={(e) => setMovements(Math.max(1, Math.round(Number(e.target.value) || 1)))}
      />
      <button
        type="button"
        disabled={submit.isPending}
        onClick={() =>
          submit.mutate({
            type: 'request_slots',
            airline,
            airport: row.airport,
            weekly_movements: movements,
          })
        }
      >
        {t('request')}
      </button>
      {row.requested > 0 && (
        <button
          type="button"
          disabled={submit.isPending}
          onClick={() =>
            submit.mutate({
              type: 'request_slots',
              airline,
              airport: row.airport,
              weekly_movements: 0,
            })
          }
        >
          {t('cancel')}
        </button>
      )}
      {unused > 0 && (
        <button
          type="button"
          disabled={submit.isPending}
          aria-label={t('returnLabel', { airport: row.code })}
          onClick={() =>
            submit.mutate({
              type: 'return_slots',
              airline,
              airport: row.airport,
              weekly_movements: unused,
            })
          }
        >
          {`${t('return')} ${unused}`}
        </button>
      )}
      {submit.isError && <ErrorNote error={submit.error} />}
    </div>
  );
}
