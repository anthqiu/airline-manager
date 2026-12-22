import { createColumnHelper } from '@tanstack/react-table';
import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import type { FleetRow } from '../../bindings/FleetRow';
import type { GameDate } from '../../bindings/GameDate';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { DataTable } from '../../components/DataTable';
import { useCatalog, useFleet, useFleetConfigs, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatDecimal, formatDuration, formatMoney } from '../../utils/format';
import { AcquireAircraftDialog } from './AcquireAircraftDialog';
import { configKey, configLabel } from './configLabel';
import { ModifyAircraftDialog, type ModifyTarget } from './ModifyAircraftDialog';

const column = createColumnHelper<FleetRow>();

/** A check this many months away or closer is highlighted. */
const CHECK_WARNING_MONTHS = 3;
/** A check can be started early from the fleet list this many months ahead. */
const CHECK_EARLY_MONTHS = 6;

/** Months from `from` to `to` (negative if `to` is earlier). */
function monthsBetween(from: GameDate, to: GameDate): number {
  return to.year * 12 + to.month - (from.year * 12 + from.month);
}

/** Props of {@link FleetScreen}. */
export type FleetScreenProps = {
  /** The company overview. */
  overview: CompanyOverview;
};

/**
 * The fleet: its configurations (type, cabin and retrofits) with how many
 * aircraft each has, then every aircraft with its contract and use, plus
 * lease, buy, modify, return and sell.
 */
export function FleetScreen({ overview }: FleetScreenProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const fleet = useFleet();
  const configs = useFleetConfigs();
  const catalog = useCatalog();
  const [modifying, setModifying] = useState<ModifyTarget | null>(null);
  const submit = useSubmitCommand();
  const [isAcquireOpen, setIsAcquireOpen] = useState(false);
  const [confirming, setConfirming] = useState<number | null>(null);

  const columns = useMemo(
    () => [
      column.accessor('id', { header: t('columns.id'), cell: (info) => `#${info.getValue()}` }),
      column.accessor((r) => configLabel(r.config, t), {
        id: 'config',
        header: t('columns.config'),
      }),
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
        cell: (info) => t('ageYears', { years: formatDecimal(info.getValue() / 12, locale, 1) }),
        meta: { isNumeric: true },
      }),
      column.accessor((r) => (r.delivery ? -1 : r.weeklyBlockMinutes), {
        id: 'use',
        header: t('columns.use'),
        cell: (info) => {
          const row = info.row.original;
          if (row.inCheck && row.checkUntil) {
            return (
              <span className="chip">
                {t('check.inCheck', {
                  check: t(`common:check.${row.inCheck}`),
                  date: t('common:shortDate', row.checkUntil),
                })}
              </span>
            );
          }
          if (row.storedSince) {
            return (
              <span className="chip">
                {row.reactivationUntil
                  ? t('storage.reactivating', {
                      date: t('common:shortDate', row.reactivationUntil),
                    })
                  : t('storage.stored', { date: t('common:shortDate', row.storedSince) })}
              </span>
            );
          }
          if (row.modificationUntil) {
            return (
              <span className="chip">
                {t('inHangar', { date: t('common:shortDate', row.modificationUntil) })}
              </span>
            );
          }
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
      column.accessor((r) => r.nextCheckDate.year * 12 + r.nextCheckDate.month, {
        id: 'maintenance',
        header: t('columns.maintenance'),
        cell: (info) => {
          const row = info.row.original;
          const isSoon = monthsBetween(overview.date, row.nextCheckDate) <= CHECK_WARNING_MONTHS;
          const label = t('check.next', {
            check: t(`common:check.${row.nextCheck}`),
            date: t('common:shortDate', row.nextCheckDate),
          });
          return isSoon && !row.inCheck ? (
            <span className="chip tone-warning">{label}</span>
          ) : (
            label
          );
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
          const startCheck = row.canStartCheck &&
            monthsBetween(overview.date, row.nextCheckDate) <= CHECK_EARLY_MONTHS && (
              <button
                type="button"
                onClick={() =>
                  submit.mutate({ type: 'start_check', aircraft: row.id, check: row.nextCheck })
                }
              >
                {t('check.start', { check: t(`common:check.${row.nextCheck}`) })}
              </button>
            );
          const modify = row.canModify && (
            <button type="button" onClick={() => setModifying({ kind: 'aircraft', aircraft: row })}>
              {t('modify.open')}
            </button>
          );
          const storage =
            row.storeCostCents !== null ? (
              <button
                type="button"
                title={t('storage.storeHint')}
                onClick={() => submit.mutate({ type: 'store_aircraft', aircraft: row.id })}
              >
                {t('storage.store', { cost: formatMoney(row.storeCostCents, locale, true) })}
              </button>
            ) : row.reactivationCostCents !== null ? (
              <button
                type="button"
                onClick={() => submit.mutate({ type: 'reactivate_aircraft', aircraft: row.id })}
              >
                {t('storage.reactivate', {
                  cost: formatMoney(row.reactivationCostCents, locale, true),
                })}
              </button>
            ) : null;
          if (!command) {
            return modify || startCheck || storage ? (
              <span className="button-row">
                {modify}
                {startCheck}
                {storage}
              </span>
            ) : null;
          }
          const label =
            command.type === 'sell_aircraft'
              ? t('sell', { proceeds: formatMoney(row.saleProceedsCents ?? 0, locale, true) })
              : row.returnPenaltyCents
                ? t('returnWithPenalty', {
                    penalty: formatMoney(row.returnPenaltyCents, locale, true),
                  })
                : t('return');
          return (
            <span className="button-row">
              {modify}
              {startCheck}
              {storage}
              {confirming === row.id ? (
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
              )}
            </span>
          );
        },
      }),
    ],
    [t, locale, confirming, submit, overview.date],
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
        <h1>
          {t('title')} <HelpButton topic="acquiring" />
        </h1>
        <button
          type="button"
          className="primary"
          data-tour="acquire"
          onClick={() => setIsAcquireOpen(true)}
        >
          {t('acquire')}
        </button>
      </header>
      {submit.isError && <ErrorNote error={submit.error} />}
      {configs.data && configs.data.length > 0 && (
        <>
          <h2>
            {t('configs.title')} <HelpButton topic="cabins" />
          </h2>
          <table className="data-table">
            <thead>
              <tr>
                <th>{t('columns.config')}</th>
                <th className="numeric">{t('spec.range')}</th>
                <th className="numeric">{t('configs.available')}</th>
                <th className="numeric">{t('configs.coming')}</th>
                <th className="numeric">{t('configs.assigned')}</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {configs.data.map((c) => (
                <tr key={configKey(c.config)}>
                  <td>{configLabel(c.config, t)}</td>
                  <td className="numeric">{formatCount(c.config.rangeKm, locale)} km</td>
                  <td className="numeric">{c.available}</td>
                  <td className="numeric">{c.coming}</td>
                  <td className="numeric">{c.assignedRoundTrips}</td>
                  <td>
                    {c.modifiable > 0 && (
                      <button
                        type="button"
                        onClick={() =>
                          setModifying({ kind: 'config', summary: c, airline: overview.airline })
                        }
                      >
                        {t('modify.all')}
                      </button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
          <h2>
            {t('aircraftTitle')} <HelpButton topic="maintenance" />
          </h2>
        </>
      )}
      <DataTable
        label={t('title')}
        columns={columns}
        data={fleet.data}
        getRowId={(r) => String(r.id)}
        emptyText={t('empty')}
      />
      <p className="hint">{t('hint')}</p>
      <p className="hint">
        {t('check.hint', {
          c: catalog.data?.terms.cCheckIntervalTurns ?? 0,
          cDown: t('months', { count: catalog.data?.terms.cCheckDowntimeTurns ?? 0 }),
          d: catalog.data?.terms.dCheckIntervalTurns ?? 0,
          dDown: t('months', { count: catalog.data?.terms.dCheckDowntimeTurns ?? 0 }),
        })}
      </p>
      {modifying && catalog.data && (
        <ModifyAircraftDialog
          target={modifying}
          type={
            catalog.data.aircraftTypes.find(
              (type) =>
                type.id ===
                (modifying.kind === 'aircraft'
                  ? modifying.aircraft.aircraftType
                  : modifying.summary.config.config.aircraftType),
            ) ?? catalog.data.aircraftTypes[0]
          }
          terms={catalog.data.terms}
          onClose={() => setModifying(null)}
        />
      )}
      {isAcquireOpen && (
        <AcquireAircraftDialog overview={overview} onClose={() => setIsAcquireOpen(false)} />
      )}
    </section>
  );
}
