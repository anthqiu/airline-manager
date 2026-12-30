import { useTranslation } from 'react-i18next';

/** Props of {@link DepartureHoursChart}. */
export interface DepartureHoursChartProps {
  /** IATA code of the airport, for the accessible description. */
  airport: string;
  /** Departures a week by local hour, index 0 = 00:00-00:59. */
  departuresByHour: number[];
}

/** Hours labelled under the bars. */
const LABELLED_HOURS = [0, 6, 12, 18];

function clock(hour: number): string {
  return `${String(hour).padStart(2, '0')}:00`;
}

/**
 * A small bar chart of when an airport's flights leave: one bar per local
 * hour, scaled to the busiest one. Hovering over an hour shows its departures.
 */
export function DepartureHoursChart({ airport, departuresByHour }: DepartureHoursChartProps) {
  const { t } = useTranslation('hubs');
  const most = Math.max(0, ...departuresByHour);
  if (most === 0) {
    return null;
  }
  const busiest = departuresByHour.indexOf(most);
  return (
    <div
      className="departure-hours"
      role="img"
      aria-label={t('departures.chart', { airport, hour: clock(busiest), count: most })}
    >
      {departuresByHour.map((count, hour) => (
        <div
          key={hour}
          className="departure-hour"
          title={t('departures.bar', { hour: clock(hour), count })}
        >
          <div className="departure-bar" style={{ height: `${(count / most) * 100}%` }} />
          {LABELLED_HOURS.includes(hour) && (
            <span className="departure-label">{String(hour).padStart(2, '0')}</span>
          )}
        </div>
      ))}
    </div>
  );
}
