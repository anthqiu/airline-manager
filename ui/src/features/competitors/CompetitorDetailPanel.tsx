import { createColumnHelper } from '@tanstack/react-table';
import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirlineId } from '../../bindings/AirlineId';
import type { FleetGroup } from '../../bindings/FleetGroup';
import type { RouteRow } from '../../bindings/RouteRow';
import { DataTable } from '../../components/DataTable';
import { useCompetitorDetail } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatMoney, formatPercentBp } from '../../utils/format';
import { IntelLocked } from '../intel/IntelLocked';
import { formatFareLevels } from '../intel/formatFareLevels';

/** Props of {@link CompetitorDetailPanel}. */
export type CompetitorDetailPanelProps = {
  /** The airline to show. */
  airline: AirlineId;
  /** Called to close the panel. */
  onClose: () => void;
};

const routeColumn = createColumnHelper<RouteRow>();
const fleetColumn = createColumnHelper<FleetGroup>();

/**
 * One airline's routes and fleet on the Competitors screen, in two tabs.
 * Another airline's detail needs the market intelligence VP; the player's
 * own is always shown.
 */
export function CompetitorDetailPanel({ airline, onClose }: CompetitorDetailPanelProps) {
  const { t } = useTranslation('intel');
  const locale = useLocale();
  const detail = useCompetitorDetail(airline);
  const [tab, setTab] = useState<'routes' | 'fleet'>('routes');

  const routeColumns = useMemo(
    () => [
      routeColumn.accessor((r) => r.stopCodes.join('–'), {
        id: 'route',
        header: t('competitor.columns.route'),
      }),
      routeColumn.accessor('distanceKm', {
        header: t('competitor.columns.distance'),
        cell: (c) => `${formatCount(c.getValue(), locale)} km`,
        meta: { isNumeric: true },
      }),
      routeColumn.accessor('weeklyRoundTrips', {
        header: t('competitor.columns.weekly'),
        meta: { isNumeric: true },
      }),
      routeColumn.accessor(
        (r) => [...new Set(r.assignments.map((a) => a.config.aircraftTypeCode))].join(', '),
        { id: 'aircraft', header: t('competitor.columns.aircraft') },
      ),
      routeColumn.accessor((r) => formatFareLevels(r.fareLevelsBp, locale), {
        id: 'fareLevels',
        header: t('competitor.columns.fareLevels'),
        meta: { isNumeric: true },
      }),
      routeColumn.accessor((r) => r.lastMonth?.outlook.passengers ?? -1, {
        id: 'passengers',
        header: t('competitor.columns.passengers'),
        cell: (c) => (c.getValue() < 0 ? '–' : formatCount(c.getValue(), locale)),
        meta: { isNumeric: true },
      }),
      routeColumn.accessor((r) => r.lastMonth?.outlook.loadFactorBp ?? -1, {
        id: 'loadFactor',
        header: t('competitor.columns.loadFactor'),
        cell: (c) => (c.getValue() < 0 ? '–' : formatPercentBp(c.getValue(), locale)),
        meta: { isNumeric: true },
      }),
      routeColumn.accessor((r) => r.lastMonth?.outlook.revenueCents ?? null, {
        id: 'revenue',
        header: t('competitor.columns.revenue'),
        cell: (c) => {
          const v = c.getValue();
          return v === null ? '–' : formatMoney(v, locale, true);
        },
        meta: { isNumeric: true },
      }),
      routeColumn.accessor((r) => r.lastMonth?.outlook.profitCents ?? null, {
        id: 'profit',
        header: t('competitor.columns.profit'),
        cell: (c) => {
          const v = c.getValue();
          return v === null ? (
            '–'
          ) : (
            <span className={v < 0 ? 'tone-negative' : undefined}>
              {formatMoney(v, locale, true)}
            </span>
          );
        },
        meta: { isNumeric: true },
      }),
    ],
    [t, locale],
  );

  const fleetColumns = useMemo(
    () => [
      fleetColumn.accessor('aircraftTypeName', {
        header: t('competitor.columns.type'),
        cell: (c) => `${c.row.original.aircraftTypeCode} · ${c.getValue()}`,
      }),
      fleetColumn.accessor((g) => g.seats.join(' / '), {
        id: 'seats',
        header: t('competitor.columns.seats'),
        meta: { isNumeric: true },
      }),
      fleetColumn.accessor('inService', {
        header: t('competitor.columns.inService'),
        meta: { isNumeric: true },
      }),
      fleetColumn.accessor('onOrder', {
        header: t('competitor.columns.onOrder'),
        meta: { isNumeric: true },
      }),
      fleetColumn.accessor('leased', {
        header: t('competitor.columns.leased'),
        meta: { isNumeric: true },
      }),
      fleetColumn.accessor('averageAgeMonths', {
        header: t('competitor.columns.age'),
        cell: (c) =>
          t('competitor.ageYears', {
            years: (c.getValue() / 12).toLocaleString(locale, { maximumFractionDigits: 1 }),
          }),
        meta: { isNumeric: true },
      }),
    ],
    [t, locale],
  );

  if (detail.isError) {
    return <div className="status">{errorMessage(detail.error)}</div>;
  }
  if (!detail.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const d = detail.data;
  return (
    <section className="competitor-detail">
      <header className="panel-header">
        <h2>{d.name}</h2>
        <button type="button" onClick={onClose}>
          {t('competitor.close')}
        </button>
      </header>
      {d.routes === null || d.fleet === null ? (
        <IntelLocked role={d.intelRole} />
      ) : (
        <>
          <div className="segmented" role="tablist">
            {(['routes', 'fleet'] as const).map((option) => (
              <button
                key={option}
                type="button"
                role="tab"
                aria-selected={tab === option}
                aria-pressed={tab === option}
                onClick={() => setTab(option)}
              >
                {t(`competitor.${option}`)}
                {option === 'routes' ? ` (${d.routes?.length ?? 0})` : ''}
              </button>
            ))}
          </div>
          {d.resultsMonth && tab === 'routes' && (
            <p className="hint">
              {t('competitor.resultsOf', { date: t('common:shortDate', d.resultsMonth) })}
            </p>
          )}
          {tab === 'routes' ? (
            <DataTable
              label={t('competitor.routes')}
              columns={routeColumns}
              data={d.routes}
              getRowId={(r) => String(r.id)}
              emptyText={t('competitor.noRoutes')}
            />
          ) : (
            <DataTable
              label={t('competitor.fleet')}
              columns={fleetColumns}
              data={d.fleet}
              getRowId={(g) => `${g.aircraftTypeCode}-${g.seats.join('-')}`}
              emptyText={t('competitor.noFleet')}
            />
          )}
        </>
      )}
    </section>
  );
}
