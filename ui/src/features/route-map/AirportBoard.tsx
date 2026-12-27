import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { FlightSchedule } from '../../bindings/FlightSchedule';
import type { ScheduledFlight } from '../../bindings/ScheduledFlight';
import { wrapWeek, useFlightClock } from '../../stores/flightClockStore';
import { airborneFraction, airportFlights, flightKey, nextRows } from './flightPosition';
import { useWeekTime } from './useWeekTime';

/** Most flights listed. */
const BOARD_ROWS = 20;

/** Which half of the board is shown. */
type BoardSide = 'departures' | 'arrivals';

/** Board halves in display order. */
const SIDES: BoardSide[] = ['departures', 'arrivals'];

/** Props of {@link AirportBoard}. */
export type AirportBoardProps = {
  /** The airport. */
  airport: AirportInfo;
  /** The week's flights. */
  schedule: FlightSchedule;
  /** Looks up an airport. */
  airportOf: (id: AirportId) => AirportInfo | undefined;
  /** Looks up an airline's name. */
  airlineName: (id: number) => string;
  /** Called when a flight is clicked. */
  onFlightClick: (flight: ScheduledFlight) => void;
  /** Called to close the board. */
  onClose: () => void;
};

/**
 * An airport's departures and arrivals board at the time of the live
 * flights: the next scheduled flights, like the screens in a terminal.
 */
export function AirportBoard({
  airport,
  schedule,
  airportOf,
  airlineName,
  onFlightClick,
  onClose,
}: AirportBoardProps) {
  const { t } = useTranslation('map');
  const weekTime = useWeekTime();
  const [side, setSide] = useState<BoardSide>('departures');
  const minute = useFlightClock((s) => Math.floor(s.minute));
  const flights = useMemo(() => airportFlights(schedule, airport.id), [schedule, airport.id]);
  const rows = nextRows(flights[side], minute, BOARD_ROWS);
  return (
    <div className="airport-board">
      <header className="panel-header">
        <h2>
          {airport.iataCode} · {airport.name}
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
      <div className="segmented" role="group" aria-label={t('flights.board')}>
        {SIDES.map((option) => (
          <button
            key={option}
            type="button"
            aria-pressed={side === option}
            onClick={() => setSide(option)}
          >
            {t(`flights.${option}`)}
          </button>
        ))}
      </div>
      {rows.length === 0 ? (
        <p className="hint">{t('flights.noFlights')}</p>
      ) : (
        <table className="board-table">
          <thead>
            <tr>
              <th>{t('flights.time')}</th>
              <th>{t(side === 'departures' ? 'flights.to' : 'flights.from')}</th>
              <th>{t('flights.airline')}</th>
            </tr>
          </thead>
          <tbody>
            {rows.map(({ flight, other, minute: at }) => {
              const place = airportOf(other);
              const isAirborne = airborneFraction(flight, wrapWeek(minute)) !== null;
              return (
                <tr key={flightKey(flight)}>
                  <td>{weekTime(at)}</td>
                  <td>
                    <button
                      type="button"
                      className="link-button"
                      title={place?.name}
                      onClick={() => onFlightClick(flight)}
                    >
                      {place?.iataCode ?? `#${other}`}
                    </button>{' '}
                    {place?.cityName}
                    {isAirborne && <span className="chip">{t('flights.inAir')}</span>}
                  </td>
                  <td>
                    {airlineName(flight.airline)}
                    {flight.aircraftTypeCode && (
                      <span className="hint"> {flight.aircraftTypeCode}</span>
                    )}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </div>
  );
}
