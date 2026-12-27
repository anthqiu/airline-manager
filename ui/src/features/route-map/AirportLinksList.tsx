import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { AirportLinks } from '../../bindings/AirportLinks';
import { useLocale } from '../../hooks/useLocale';
import { formatCount, formatPercentBp } from '../../utils/format';
import { SUPPLY_COLORS } from './trafficStyle';

/** Links listed before "show all". */
const SHORT_LIST = 10;

/** Props of {@link AirportLinksList}. */
export type AirportLinksListProps = {
  /** The links from the core, most demand first. */
  links: AirportLinks;
  /** Looks up an airport. */
  airportOf: (id: AirportId) => AirportInfo | undefined;
  /** Called when a linked airport is clicked. */
  onAirportClick: (airport: AirportId) => void;
};

/**
 * Supply and demand between the selected airport and other cities, one entry
 * per link drawn on the map: demand, seats and how much of it they cover.
 */
export function AirportLinksList({ links, airportOf, onAirportClick }: AirportLinksListProps) {
  const { t } = useTranslation('map');
  const locale = useLocale();
  const [isLong, setIsLong] = useState(false);
  const shown = isLong ? links.links : links.links.slice(0, SHORT_LIST);
  return (
    <section className="airport-links">
      <h3>{t('links.title')}</h3>
      {links.links.length === 0 ? (
        <p className="hint">{t('links.none')}</p>
      ) : (
        <p className="hint">{t('links.hint')}</p>
      )}
      <ul className="plain-list">
        {shown.map((link) => (
          <li key={link.city}>
            <div className="link-row">
              <span className="legend-dot" style={{ background: SUPPLY_COLORS[link.supply] }} />
              <button
                type="button"
                className="link-button"
                onClick={() => onAirportClick(link.airport)}
              >
                {airportOf(link.airport)?.iataCode ?? `#${link.airport}`}
              </button>
              <span>{link.cityName}</span>
              <span className="link-coverage">{formatPercentBp(link.coverageBp, locale, 0)}</span>
            </div>
            <div className="hint indent">
              {t('links.line', {
                demand: formatCount(link.monthlyDemand, locale),
                seats: formatCount(link.monthlySeats, locale),
              })}
            </div>
            {link.weeklyFlights > 0 && (
              <div className="hint indent">
                {t('links.flights', {
                  flights: formatCount(link.weeklyFlights, locale),
                  own: formatCount(link.ownWeeklyFlights, locale),
                })}
              </div>
            )}
          </li>
        ))}
      </ul>
      {links.links.length > SHORT_LIST && (
        <button type="button" onClick={() => setIsLong(!isLong)}>
          {isLong ? t('links.showLess') : t('links.showAll', { total: links.links.length })}
        </button>
      )}
    </section>
  );
}
