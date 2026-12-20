import { createColumnHelper } from '@tanstack/react-table';
import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import type { FleetRow } from '../../bindings/FleetRow';
import { DataTable } from '../../components/DataTable';
import { useFleet, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatDuration, formatMoney } from '../../utils/format';
import { AcquireAircraftDialog } from './AcquireAircraftDialog';

const column = createColumnHelper<FleetRow>();

/** Props of {@link FleetScreen}. */
export type FleetScreenProps = {
  /** The company overview. */
  overview: CompanyOverview;
};

/** The fleet: every aircraft with its contract and use, plus lease, buy, return and sell. */
export function FleetScreen({ overview }: FleetScreenProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const fleet = useFleet();
  const submit = useSubmitCommand();
  const [isAcquireOpen, setIsAcquireOpen] = useState(false);
  const [confirming, setConfirming] = useState<number | null>(null);

  const columns = useMemo(
    () => [
      column.accessor('id', { header: t('columns.id'), cell: (info) => `#${info.getValue()}` }),
      column.accessor('aircraftTypeCode', { header: t('columns.type') }),
      column.accessor((r) => r.ownership.kind, {
        id: 'ownership',
        header: t('columns.ownership'),
        cell: (info) => {
          const ownership = info.row.original.ownership;
          return ownership.kind === 'owned'
            ? t('owned', { value: formatMoney(ownership.book_value_cents, locale, true) })
            : t('dryLease', {
                rent: formatMoney(ownership.rent_cents_per_month, locale, true),
                end: t('common:shortDate', ownership.lease_end),
              });
        },
      }),
      column.accessor('ageMonths', {
        header: t('columns.age'),
        cell: (info) => t('ageYears', { years: (info.getValue() / 12).toFixed(1) }),
        meta: { isNumeric: true },
      }),
      column.accessor((r) => (r.delivery ? -1 : r.weeklyBlockMinutes), {
        id: 'use',
        header: t('columns.use'),
        cell: (info) => {
          const row = info.row.original;
          if (row.delivery) {
            return (
              <span className="chip">
                {t('onOrder', { date: t('common:shortDate', row.delivery) })}
              </span>
            );
          }
          return t('weeklyUse', {
            legs: row.weeklyLegs,
            block: formatDuration(row.weeklyBlockMinutes),
            mode: t(`rotation.${row.rotationMode}`),
          });
        },
      }),
      column.display({
        id: 'actions',
        header: '',
        cell: (info) => {
          const row = info.row.original;
          const command =
            row.saleProceedsCents !== null
              ? { type: 'sell_aircraft' as const, aircraft: row.id }
              : row.returnPenaltyCents !== null
                ? { type: 'return_aircraft' as const, aircraft: row.id }
                : null;
          if (!command) {
            return null;
          }
          const label =
            command.type === 'sell_aircraft'
              ? t('sell', { proceeds: formatMoney(row.saleProceedsCents ?? 0, locale, true) })
              : row.returnPenaltyCents
                ? t('returnWithPenalty', {
                    penalty: formatMoney(row.returnPenaltyCents, locale, true),
                  })
                : t('return');
          return confirming === row.id ? (
            <button
              type="button"
              className="danger"
              onClick={() => submit.mutate(command, { onSettled: () => setConfirming(null) })}
            >
              {t('confirm', { action: label })}
            </button>
          ) : (
            <button type="button" onClick={() => setConfirming(row.id)}>
              {label}
            </button>
          );
        },
      }),
    ],
    [t, locale, confirming, submit],
  );

  if (fleet.isError) {
    return <div className="status">{errorMessage(fleet.error)}</div>;
  }
  if (!fleet.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  return (
    <section className="page">
      <header className="screen-header">
        <h1>{t('title')}</h1>
        <button type="button" className="primary" onClick={() => setIsAcquireOpen(true)}>
          {t('acquire')}
        </button>
      </header>
      {submit.isError && <p className="error">{errorMessage(submit.error)}</p>}
      <DataTable
        label={t('title')}
        columns={columns}
        data={fleet.data}
        getRowId={(r) => String(r.id)}
        emptyText={t('empty')}
      />
      <p className="hint">{t('hint')}</p>
      {isAcquireOpen && (
        <AcquireAircraftDialog overview={overview} onClose={() => setIsAcquireOpen(false)} />
      )}
    </section>
  );
}
