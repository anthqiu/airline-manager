import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Command } from '../../bindings/Command';
import type { RouteDetail } from '../../bindings/RouteDetail';
import type { RouteId } from '../../bindings/RouteId';
import type { ServicePreset } from '../../bindings/ServicePreset';
import { EChart } from '../../components/EChart';
import { EstimateTable } from '../../components/EstimateTable';
import { FareSlider } from '../../components/FareSlider';
import { timeSeriesOption } from '../../components/chartOptions';
import { useCatalog, useEstimate, useRouteDetail, useSubmitCommand } from '../../hooks/gameQueries';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { formatCount, formatDuration, formatMoney, formatPercentBp } from '../../utils/format';

/** Most weekly round trips the form offers. */
const MAX_WEEKLY_ROUND_TRIPS = 42;
/** Slider step of the protection share. Unit: basis points. */
const PROTECTION_STEP_BP = 500;
/** Slider step of the overbooking rate. Unit: basis points. */
const OVERBOOKING_STEP_BP = 50;
/** Service presets in the order the form lists them. */
const SERVICE_PRESETS: ServicePreset[] = ['low_cost', 'standard', 'premium'];

/** Props of {@link RouteDetailPanel}. */
export type RouteDetailPanelProps = {
  /** The route to show. */
  route: RouteId;
  /** Closes the panel. */
  onClose: () => void;
};

/**
 * One route's settings and history. Changing a setting shows the core's
 * estimate of the effect; "Apply" queues the change for this turn.
 */
export function RouteDetailPanel({ route, onClose }: RouteDetailPanelProps) {
  const { t } = useTranslation('routes');
  const detail = useRouteDetail(route);
  if (detail.isError) {
    return <p className="error">{errorMessage(detail.error)}</p>;
  }
  if (!detail.data) {
    return <p className="hint">{t('common:loading')}</p>;
  }
  return <RouteEditor detail={detail.data} onClose={onClose} />;
}

/** The editor once the detail has loaded. */
function RouteEditor({ detail, onClose }: { detail: RouteDetail; onClose: () => void }) {
  const { t } = useTranslation('routes');
  const locale = useLocale();
  const catalog = useCatalog();
  const submit = useSubmitCommand();
  const [draft, setDraft] = useState<Command | null>(null);
  const [isClosing, setIsClosing] = useState(false);
  const route = detail.row.id;
  const estimate = useEstimate(useDebouncedValue(draft), route);

  const typeCode = (id: number) =>
    catalog.data?.aircraftTypes.find((type) => type.id === id)?.typeCode ?? `#${id}`;
  const fare = draft?.type === 'set_base_fare' ? draft.base_fare_cents : detail.row.baseFareCents;
  const trips =
    draft?.type === 'set_frequency' ? draft.weekly_round_trips : detail.row.weeklyRoundTrips;
  const aircraftType =
    draft?.type === 'set_route_aircraft_type' ? draft.aircraft_type : detail.row.aircraftType;
  const protection = draft?.type === 'set_protection' ? draft.protection_bp : detail.protectionBp;
  const overbooking =
    draft?.type === 'set_overbooking' ? draft.overbooking_bp : detail.overbookingBp;
  const servicePreset =
    draft?.type === 'set_route_service' ? draft.preset : detail.row.servicePreset;

  const handleApply = () => {
    if (draft) {
      submit.mutate(draft, { onSuccess: () => setDraft(null) });
    }
  };
  const handleClose = () => {
    submit.mutate({ type: 'close_route', route }, { onSuccess: onClose });
  };

  const chartOption = useMemo(
    () =>
      timeSeriesOption(
        detail.history.map((m) => t('common:shortDate', m.date)),
        [
          { name: t('chart.revenue'), values: detail.history.map((m) => m.outlook.revenueCents) },
          {
            name: t('chart.profit'),
            values: detail.history.map((m) => m.outlook.profitCents),
            kind: 'bar',
          },
        ],
        (cents) => formatMoney(cents, locale, true),
      ),
    [detail.history, t, locale],
  );
  const last = detail.row.lastMonth;

  return (
    <div className="route-detail">
      <header className="dialog-header">
        <h2>
          {detail.row.originCode} – {detail.row.destinationCode}
        </h2>
        <button
          type="button"
          className="icon-button"
          aria-label={t('common:close')}
          onClick={onClose}
        >
          ×
        </button>
      </header>
      <p className="hint">
        {t('summary', {
          distance: formatCount(detail.row.distanceKm, locale),
          block: formatDuration(detail.blockMinutes),
        })}
      </p>
      {last && (
        <dl className="stats">
          <dt>{t('columns.passengers')}</dt>
          <dd>{formatCount(last.outlook.passengers, locale)}</dd>
          <dt>{t('columns.loadFactor')}</dt>
          <dd>{formatPercentBp(last.outlook.loadFactorBp, locale)}</dd>
          <dt>{t('averageFare')}</dt>
          <dd>{formatMoney(last.averageFareCents, locale)}</dd>
          <dt>{t('routeDemand')}</dt>
          <dd>
            {formatCount(last.routeDemand, locale)} / {formatCount(last.marketDemand, locale)}
          </dd>
          <dt>{t('deniedBoardings')}</dt>
          <dd>{formatCount(last.deniedBoardings, locale)}</dd>
          <dt>{t('columns.profit')}</dt>
          <dd className={last.outlook.profitCents < 0 ? 'tone-negative' : undefined}>
            {formatMoney(last.outlook.profitCents, locale)}
          </dd>
        </dl>
      )}

      <h3>{t('settings')}</h3>
      <div className="form">
        <FareSlider
          value={fare}
          min={detail.minFareCents}
          max={detail.maxFareCents}
          suggested={detail.suggestedFareCents}
          onChange={(cents) => setDraft({ type: 'set_base_fare', route, base_fare_cents: cents })}
        />
        <p className="hint">
          {t('buckets', {
            fares: detail.bucketFaresCents.map((c) => formatMoney(c, locale)).join(' / '),
          })}
        </p>
        <label className="field">
          <span>{t('columns.frequency')}</span>
          <input
            type="number"
            min={1}
            max={MAX_WEEKLY_ROUND_TRIPS}
            value={trips}
            onChange={(event) =>
              setDraft({
                type: 'set_frequency',
                route,
                weekly_round_trips: Math.min(
                  MAX_WEEKLY_ROUND_TRIPS,
                  Math.max(1, Number(event.target.value) || 1),
                ),
              })
            }
          />
        </label>
        <label className="field">
          <span>{t('columns.type')}</span>
          <select
            value={aircraftType}
            onChange={(event) =>
              setDraft({
                type: 'set_route_aircraft_type',
                route,
                aircraft_type: Number(event.target.value),
              })
            }
          >
            {detail.eligibleTypes.map((id) => (
              <option key={id} value={id}>
                {typeCode(id)}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>{t('service', { class: t(`common:routeClass.${detail.row.routeClass}`) })}</span>
          <select
            value={servicePreset}
            onChange={(event) =>
              setDraft({
                type: 'set_route_service',
                route,
                preset: event.target.value as ServicePreset,
              })
            }
          >
            {SERVICE_PRESETS.map((preset) => (
              <option key={preset} value={preset}>
                {t(`common:servicePreset.${preset}`)}
              </option>
            ))}
          </select>
        </label>
        <label className="field">
          <span>
            {t('protection')}: <strong>{formatPercentBp(protection, locale, 0)}</strong>
          </span>
          <input
            type="range"
            min={0}
            max={10000}
            step={PROTECTION_STEP_BP}
            value={protection}
            onChange={(event) =>
              setDraft({ type: 'set_protection', route, protection_bp: Number(event.target.value) })
            }
          />
          <span className="hint">{t('protectionHint')}</span>
        </label>
        <label className="field">
          <span>
            {t('overbooking')}: <strong>{formatPercentBp(overbooking, locale)}</strong>
          </span>
          <input
            type="range"
            min={0}
            max={detail.maxOverbookingBp}
            step={OVERBOOKING_STEP_BP}
            value={overbooking}
            onChange={(event) =>
              setDraft({
                type: 'set_overbooking',
                route,
                overbooking_bp: Number(event.target.value),
              })
            }
          />
          <span className="hint">{t('overbookingHint')}</span>
        </label>
      </div>
      {draft && (
        <>
          {estimate.isError ? (
            <p className="error">{errorMessage(estimate.error)}</p>
          ) : (
            <EstimateTable estimate={estimate.data} isUpdating={estimate.isFetching} />
          )}
          <div className="button-row">
            <button type="button" onClick={() => setDraft(null)}>
              {t('common:cancel')}
            </button>
            <button
              type="button"
              className="primary"
              disabled={submit.isPending || estimate.isError}
              onClick={handleApply}
            >
              {t('apply')}
            </button>
          </div>
        </>
      )}
      {submit.isError && <p className="error">{errorMessage(submit.error)}</p>}

      {detail.history.length > 0 && (
        <>
          <h3>{t('history')}</h3>
          <EChart option={chartOption} height={200} label={t('history')} />
        </>
      )}

      <div className="button-row danger-zone">
        {isClosing ? (
          <>
            <span className="hint">{t('closeConfirm')}</span>
            <button type="button" onClick={() => setIsClosing(false)}>
              {t('common:cancel')}
            </button>
            <button type="button" className="danger" onClick={handleClose}>
              {t('closeRoute')}
            </button>
          </>
        ) : (
          <button type="button" className="danger" onClick={() => setIsClosing(true)}>
            {t('closeRoute')}
          </button>
        )}
      </div>
    </div>
  );
}
