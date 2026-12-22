import { createColumnHelper } from '@tanstack/react-table';
import { useCallback, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { HubRow } from '../../bindings/HubRow';
import type { ItineraryRow } from '../../bindings/ItineraryRow';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { DataTable } from '../../components/DataTable';
import { useCompetitors, useHubOverview, useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatDuration, formatMoney } from '../../utils/format';

const hubColumn = createColumnHelper<HubRow>();
const itineraryColumn = createColumnHelper<ItineraryRow>();

/**
 * The player's hubs: where passengers change between its flights, what
 * connected there last month, airports that could become hubs, and the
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
  const setWaves = useCallback(
    (airport: number, waves: number) => {
      if (player !== undefined) {
        mutate({ type: 'set_hub_waves', airline: player, airport, waves });
      }
    },
    [mutate, player],
  );
  const maxWaves = overview.data?.maxWaves ?? 0;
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
      hubColumn.accessor('waves', {
        header: t('columns.waves'),
        cell: (info) => (
          <select
            value={info.getValue()}
            disabled={submit.isPending}
            aria-label={t('wavesLabel', { airport: info.row.original.code })}
            onChange={(e) => setWaves(info.row.original.airport, Number(e.target.value))}
          >
            {Array.from({ length: maxWaves + 1 }, (_, n) => (
              <option key={n} value={n}>
                {n === 0 ? t('noWaves') : t('waveCount', { count: n })}
              </option>
            ))}
          </select>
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
    [t, locale, setHub, setWaves, maxWaves, submit.isPending],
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
        {t('wavesHint')} <HelpButton topic="waves" />
      </p>
      <details className="hint waves-guide">
        <summary>{t('wavesGuide.title')}</summary>
        <p>
          {t('wavesGuide.rule', {
            min: formatDuration(data.connectionMinutes[0]),
            max: formatDuration(data.connectionMinutes[1]),
          })}
        </p>
        <ul>
          <li>{t('wavesGuide.none')}</li>
          <li>{t('wavesGuide.few')}</li>
          <li>{t('wavesGuide.three')}</li>
          <li>{t('wavesGuide.four')}</li>
        </ul>
        <p>{t('wavesGuide.check')}</p>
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
