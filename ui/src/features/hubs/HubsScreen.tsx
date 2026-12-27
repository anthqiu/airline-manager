import { createColumnHelper } from '@tanstack/react-table';
import { useCallback, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { HubRow } from '../../bindings/HubRow';
import type { HubSchedule } from '../../bindings/HubSchedule';
import type { ItineraryRow } from '../../bindings/ItineraryRow';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { DataTable } from '../../components/DataTable';
import { useCompetitors, useHubOverview, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatDuration, formatMoney } from '../../utils/format';
import { DepartureHoursChart } from './DepartureHoursChart';

const hubColumn = createColumnHelper<HubRow>();
const itineraryColumn = createColumnHelper<ItineraryRow>();

/** Timetable styles in the order they are offered. */
const HUB_SCHEDULES: HubSchedule[] = ['rolling', 'business', 'connecting', 'gateway'];

/**
 * The player's hubs: where passengers change between its flights, how and
 * when its flights leave, what connected there last month, airports that could become hubs, and the
 * busiest connecting itineraries.
 */
export function HubsScreen() {
  const { t } = useTranslation('hubs');
  const locale = useLocale();
  const overview = useHubOverview();
  const competitors = useCompetitors();
  const submit = useSubmitCommand();
  const [candidate, setCandidate] = useState<number | null>(null);
  const player = competitors.data?.find((c) => c.isSelf)?.airline;

  const { mutate } = submit;
  const setSchedule = useCallback(
    (airport: number, schedule: HubSchedule) => {
      if (player !== undefined) {
        mutate({ type: 'set_hub_schedule', airline: player, airport, schedule });
      }
    },
    [mutate, player],
  );
  const setHub = useCallback(
    (airport: number, isHub: boolean) => {
      if (player !== undefined) {
        mutate({ type: 'set_hub', airline: player, airport, is_hub: isHub });
      }
    },
    [mutate, player],
  );

  const hubColumns = useMemo(
    () => [
      hubColumn.accessor((r) => `${r.code} · ${r.city}`, {
        id: 'airport',
        header: t('columns.airport'),
        cell: (info) => (
          <>
            {info.getValue()}
            {info.row.original.isHomeBase && <span className="chip">{t('homeBase')}</span>}
          </>
        ),
      }),
      hubColumn.accessor('routes', { header: t('columns.routes'), meta: { isNumeric: true } }),
      hubColumn.accessor('schedule', {
        header: t('columns.schedule'),
        cell: (info) => (
          <select
            value={info.getValue()}
            disabled={submit.isPending}
            aria-label={t('scheduleLabel', { airport: info.row.original.code })}
            onChange={(e) => setSchedule(info.row.original.airport, e.target.value as HubSchedule)}
          >
            {HUB_SCHEDULES.map((schedule) => (
              <option key={schedule} value={schedule}>
                {t(`schedules.${schedule}`)}
              </option>
            ))}
          </select>
        ),
      }),
      hubColumn.display({
        id: 'departures',
        header: t('columns.departures'),
        cell: (info) => (
          <DepartureHoursChart
            airport={info.row.original.code}
            departuresByHour={info.row.original.departuresByHour}
          />
        ),
      }),
      hubColumn.accessor('connectingPassengers', {
        header: t('columns.connecting'),
        cell: (info) => formatCount(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      hubColumn.accessor('itineraries', {
        header: t('columns.itineraries'),
        meta: { isNumeric: true },
      }),
      hubColumn.accessor('revenueCents', {
        header: t('columns.revenue'),
        cell: (info) => formatMoney(info.getValue(), locale, true),
        meta: { isNumeric: true },
      }),
      hubColumn.display({
        id: 'actions',
        header: '',
        cell: (info) =>
          info.row.original.isHomeBase ? null : (
            <button
              type="button"
              disabled={submit.isPending}
              onClick={() => setHub(info.row.original.airport, false)}
            >
              {t('remove')}
            </button>
          ),
      }),
    ],
    [t, locale, setHub, setSchedule, submit.isPending],
  );

  const itineraryColumns = useMemo(
    () => [
      itineraryColumn.accessor((r) => r.codes.join('–'), {
        id: 'itinerary',
        header: t('columns.itinerary'),
      }),
      itineraryColumn.accessor('weeklyConnections', {
        header: t('columns.weekly'),
        meta: { isNumeric: true },
      }),
      itineraryColumn.accessor('averageWaitMinutes', {
        header: t('columns.wait'),
        cell: (info) => formatDuration(info.getValue()),
        meta: { isNumeric: true },
      }),
      itineraryColumn.accessor('demand', {
        header: t('columns.demand'),
        cell: (info) => formatCount(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      itineraryColumn.accessor('passengers', {
        header: t('columns.passengers'),
        cell: (info) => formatCount(info.getValue(), locale),
        meta: { isNumeric: true },
      }),
      itineraryColumn.accessor('revenueCents', {
        header: t('columns.revenue'),
        cell: (info) => formatMoney(info.getValue(), locale, true),
        meta: { isNumeric: true },
      }),
    ],
    [t, locale],
  );

  if (overview.isError) {
    return <div className="status">{errorMessage(overview.error)}</div>;
  }
  if (!overview.data) {
    return <div className="status">{t('common:loading')}</div>;
  }
  const data = overview.data;
  const named = data.hubs.length - 1;
  const canAdd = named < data.maxExtraHubs && data.candidates.length > 0;
  const picked = candidate ?? data.candidates[0]?.airport ?? null;
  return (
    <section className="page">
      <header className="screen-header">
        <h1>
          {t('title')} <HelpButton topic="hubs" />
        </h1>
      </header>
      <p className="hint">
        {t('intro', {
          min: formatDuration(data.connectionMinutes[0]),
          max: formatDuration(data.connectionMinutes[1]),
        })}
      </p>
      <p className="hint">
        {t('scheduleHint')} <HelpButton topic="waves" />
      </p>
      <details className="hint schedule-guide">
        <summary>{t('scheduleGuide.title')}</summary>
        <ul>
          {HUB_SCHEDULES.map((schedule) => (
            <li key={schedule}>{t(`scheduleGuide.${schedule}`)}</li>
          ))}
        </ul>
        <p>{t('scheduleGuide.longHaul')}</p>
        <p>{t('scheduleGuide.check')}</p>
      </details>
      <DataTable
        label={t('title')}
        columns={hubColumns}
        data={data.hubs}
        getRowId={(r) => String(r.airport)}
        emptyText={t('empty')}
      />
      <div className="hub-add">
        <label>
          {t('add.label')}
          <select
            value={picked ?? ''}
            disabled={!canAdd}
            onChange={(e) => setCandidate(Number(e.target.value))}
          >
            {data.candidates.map((c) => (
              <option key={c.airport} value={c.airport}>
                {t('add.option', { code: c.code, city: c.city, count: c.routes })}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          disabled={!canAdd || picked === null || submit.isPending}
          onClick={() => picked !== null && setHub(picked, true)}
        >
          {t('add.button')}
        </button>
        <span className="hint">
          {t('add.cost', {
            amount: formatMoney(data.monthlyCostCents, locale),
            named,
            max: data.maxExtraHubs,
          })}
        </span>
        {submit.isError && <ErrorNote error={submit.error} />}
      </div>
      <h2>{t('itineraries.title')}</h2>
      <DataTable
        label={t('itineraries.title')}
        columns={itineraryColumns}
        data={data.topItineraries}
        getRowId={(r) => r.codes.join('-')}
        emptyText={t('itineraries.empty')}
      />
    </section>
  );
}
