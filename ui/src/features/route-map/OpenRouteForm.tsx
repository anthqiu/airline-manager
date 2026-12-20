import { type FormEvent, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftTypeId } from '../../bindings/AircraftTypeId';
import type { Command } from '../../bindings/Command';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import type { MarketInfo } from '../../bindings/MarketInfo';
import type { ServicePreset } from '../../bindings/ServicePreset';
import { EstimateTable } from '../../components/EstimateTable';
import { FareSlider } from '../../components/FareSlider';
import { useCatalog, useEstimate, useFleet, useSubmitCommand } from '../../hooks/gameQueries';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import { formatDuration } from '../../utils/format';

/** Weekly round trips suggested for a new route (daily), if one aircraft can fly them. */
const DEFAULT_WEEKLY_ROUND_TRIPS = 7;

/** Service presets in the order the form lists them. */
const SERVICE_PRESETS: ServicePreset[] = ['low_cost', 'standard', 'premium'];

/** Most weekly round trips the form offers. */
const MAX_WEEKLY_ROUND_TRIPS = 42;

/** Props of {@link OpenRouteForm}. */
export type OpenRouteFormProps = {
  /** The company overview. */
  overview: CompanyOverview;
  /** The market to serve. */
  market: MarketInfo;
  /** Called once the route is queued. */
  onOpened: () => void;
};

/**
 * Form to open a route: aircraft type, weekly round trips and base fare, with
 * the core's estimate of next month's results.
 */
export function OpenRouteForm({ overview, market, onOpened }: OpenRouteFormProps) {
  const { t } = useTranslation('map');
  const catalog = useCatalog();
  const fleet = useFleet();
  const submit = useSubmitCommand();
  const showNotice = useUiStore((s) => s.showNotice);

  const fleetCounts = useMemo(() => {
    const counts = new Map<AircraftTypeId, number>();
    for (const row of fleet.data ?? []) {
      counts.set(row.aircraftType, (counts.get(row.aircraftType) ?? 0) + 1);
    }
    return counts;
  }, [fleet.data]);
  // Types in the fleet first, then the rest in catalogue order.
  const fits = market.types
    .filter((fit) => fit.inRange)
    .sort(
      (a, b) =>
        Number(fleetCounts.has(b.aircraftType)) - Number(fleetCounts.has(a.aircraftType)) ||
        a.aircraftType - b.aircraftType,
    );
  const defaultFit = fits.find((fit) => fleetCounts.has(fit.aircraftType)) ?? fits[0];

  const [aircraftType, setAircraftType] = useState<AircraftTypeId | undefined>(
    defaultFit?.aircraftType,
  );
  const [trips, setTrips] = useState(
    Math.max(
      1,
      Math.min(
        DEFAULT_WEEKLY_ROUND_TRIPS,
        defaultFit?.roundTripsPerAircraftPerWeek ?? DEFAULT_WEEKLY_ROUND_TRIPS,
      ),
    ),
  );
  const [fare, setFare] = useState(market.suggestedFareCents);
  const [servicePreset, setServicePreset] = useState<ServicePreset>(market.defaultServicePreset);

  const command: Command | null =
    aircraftType === undefined
      ? null
      : {
          type: 'open_route',
          airline: overview.airline,
          origin: market.origin,
          destination: market.destination,
          aircraft_type: aircraftType,
          weekly_round_trips: trips,
          base_fare_cents: fare,
          service_preset: servicePreset,
        };
  const estimate = useEstimate(useDebouncedValue(command));

  if (fits.length === 0) {
    return <p className="error">{t('open.noTypeInRange')}</p>;
  }
  const typeName = (id: AircraftTypeId) =>
    catalog.data?.aircraftTypes.find((type) => type.id === id)?.typeCode ?? `#${id}`;
  const chosenFit = fits.find((fit) => fit.aircraftType === aircraftType);

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (!command) {
      return;
    }
    submit.mutate(command, {
      onSuccess: () => {
        showNotice(
          t('open.queued', { origin: market.originCode, destination: market.destinationCode }),
        );
        onOpened();
      },
    });
  };

  return (
    <form className="form" onSubmit={handleSubmit}>
      <h3>{t('open.title')}</h3>
      <label className="field">
        <span>{t('open.aircraftType')}</span>
        <select
          value={aircraftType}
          onChange={(event) => setAircraftType(Number(event.target.value))}
        >
          {fits.map((fit) => (
            <option key={fit.aircraftType} value={fit.aircraftType}>
              {t('open.typeOption', {
                type: typeName(fit.aircraftType),
                owned: fleetCounts.get(fit.aircraftType) ?? 0,
              })}
            </option>
          ))}
        </select>
      </label>
      {chosenFit && (
        <p className="hint">
          {t('open.typeFit', {
            block: formatDuration(chosenFit.blockMinutes),
            trips: chosenFit.roundTripsPerAircraftPerWeek,
          })}
        </p>
      )}
      <label className="field">
        <span>{t('open.service', { class: t(`common:routeClass.${market.routeClass}`) })}</span>
        <select
          value={servicePreset}
          onChange={(event) => setServicePreset(event.target.value as ServicePreset)}
        >
          {SERVICE_PRESETS.map((preset) => (
            <option key={preset} value={preset}>
              {t(`common:servicePreset.${preset}`)}
            </option>
          ))}
        </select>
      </label>
      <label className="field">
        <span>{t('open.weeklyRoundTrips')}</span>
        <input
          type="number"
          min={1}
          max={MAX_WEEKLY_ROUND_TRIPS}
          value={trips}
          onChange={(event) =>
            setTrips(Math.min(MAX_WEEKLY_ROUND_TRIPS, Math.max(1, Number(event.target.value) || 1)))
          }
        />
      </label>
      <FareSlider
        value={fare}
        min={market.minFareCents}
        max={market.maxFareCents}
        suggested={market.suggestedFareCents}
        onChange={setFare}
      />
      {estimate.isError ? (
        <p className="error">{errorMessage(estimate.error)}</p>
      ) : (
        <EstimateTable estimate={estimate.data} isUpdating={estimate.isFetching} />
      )}
      {submit.isError && <p className="error">{errorMessage(submit.error)}</p>}
      <button
        type="submit"
        className="primary"
        disabled={!command || submit.isPending || estimate.isError}
      >
        {t('open.submit')}
      </button>
      <p className="hint">{t('open.hint')}</p>
    </form>
  );
}
