import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { FlightSchedule } from '../../bindings/FlightSchedule';
import type { RouteId } from '../../bindings/RouteId';
import type { ScheduledFlight } from '../../bindings/ScheduledFlight';
import { useLocale } from '../../hooks/useLocale';
import { useFlightClock } from '../../stores/flightClockStore';
import { formatCount, formatDuration, formatPercentBp } from '../../utils/format';
import { airborneFraction, flightEnds } from './flightPosition';
import { useWeekTime } from './useWeekTime';

/** Props of {@link FlightPanel}. */
export type FlightPanelProps = {
  /** The flight to show. */
  flight: ScheduledFlight;
  /** The schedule it belongs to. */
  schedule: FlightSchedule;
  /** Looks up an airport. */
  airportOf: (id: AirportId) => AirportInfo | undefined;
  /** Name of the operating airline. */
  airlineName: string;
  /** Called to open the flight's route popup. */
  onRouteClick: (route: RouteId) => void;
  /** Called when one of the flight's airports is clicked. */
  onAirportClick: (airport: AirportId) => void;
  /** Called to close the panel. */
  onClose: () => void;
};

/**
 * The live flight view's side panel for one flight: its airline and
 * airports, scheduled times, aircraft and progress at the time shown.
 */
export function FlightPanel({
  flight,
  schedule,
  airportOf,
  airlineName,
  onRouteClick,
  onAirportClick,
  onClose,
}: FlightPanelProps) {
  const { t } = useTranslation('map');
  const locale = useLocale();
  const weekTime = useWeekTime();
  const minute = useFlightClock((s) => Math.floor(s.minute));
  const { from, to } = flightEnds(flight, schedule.paths);
  const fraction = airborneFraction(flight, minute);
  const airborneMinutes = flight.landingMinute - flight.takeoffMinute;
  const end = (id: AirportId, label: string, time: number) => {
    const airport = airportOf(id);
    return (
      <div>
        <button type="button" className="flight-code" onClick={() => onAirportClick(id)}>
          {airport?.iataCode ?? `#${id}`}
        </button>
        <div>{airport?.cityName ?? airport?.name}</div>
        <div className="hint">{label}</div>
        <div className="flight-time">{weekTime(time)}</div>
      </div>
    );
  };
  return (
    <div className="flight-panel">
      <header className="panel-header">
        <h2>{airlineName}</h2>
        <button
          type="button"
          className="icon-button"
          aria-label={t('common:close')}
          onClick={onClose}
        >
          ×
        </button>
      </header>
      <div className="flight-ends">
        {end(from, t('flights.departs'), flight.departureMinute)}
        {end(to, t('flights.arrives'), flight.arrivalMinute)}
      </div>
      <progress max={1} value={fraction ?? 0} aria-label={t('flights.progress')} />
      <p className="hint">
        {fraction === null
          ? t('flights.notAirborne')
          : t('flights.progressLine', {
              percent: formatPercentBp(fraction * 10000, locale, 0),
              remaining: formatDuration(Math.round(airborneMinutes * (1 - fraction))),
            })}
      </p>
      <dl className="stats">
        <dt>{t('flights.aircraft')}</dt>
        <dd title={flight.aircraftTypeCode === null ? t('flights.typeHidden') : undefined}>
          {flight.aircraftTypeCode === null
            ? '–'
            : `${flight.aircraftTypeCode} · #${flight.aircraft}`}
        </dd>
        <dt>{t('flights.seats')}</dt>
        <dd title={flight.seats === null ? t('flights.typeHidden') : undefined}>
          {flight.seats === null ? '–' : formatCount(flight.seats, locale)}
        </dd>
        <dt>{t('flights.distance')}</dt>
        <dd>{formatCount(schedule.paths[flight.path].distanceKm, locale)} km</dd>
        <dt>{t('flights.blockTime')}</dt>
        <dd>{formatDuration(flight.arrivalMinute - flight.departureMinute)}</dd>
      </dl>
      <button type="button" onClick={() => onRouteClick(flight.route)}>
        {t('flights.showRoute')}
      </button>
    </div>
  );
}
