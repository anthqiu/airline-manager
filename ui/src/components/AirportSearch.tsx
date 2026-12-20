import { useMemo, useState } from 'react';
import type { AirportInfo } from '../bindings/AirportInfo';

/** Matches shown at most. */
const MAX_MATCHES = 8;

/** Props of {@link AirportSearch}. */
export type AirportSearchProps = {
  /** Airports to search. */
  airports: AirportInfo[];
  /** Called with the chosen airport; the search box is cleared. */
  onPick: (airport: AirportInfo) => void;
  /** Placeholder and accessible name of the search box. */
  label: string;
  /** Highlighted airport in the results, if any. */
  selected?: number;
};

/**
 * Search box for airports by IATA code, airport name or city. Only airports
 * that serve a city are found; an exact code comes first, then larger cities.
 */
export function AirportSearch({ airports, onPick, label, selected }: AirportSearchProps) {
  const [search, setSearch] = useState('');
  const candidates = useMemo(
    () =>
      airports
        .filter((a) => a.city !== null)
        .sort((a, b) => (b.cityPopulationThousands ?? 0) - (a.cityPopulationThousands ?? 0)),
    [airports],
  );
  const matches = useMemo(
    () => findAirports(candidates, search).slice(0, MAX_MATCHES),
    [candidates, search],
  );

  return (
    <div className="airport-search">
      <input
        type="search"
        placeholder={label}
        aria-label={label}
        value={search}
        onChange={(event) => setSearch(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === 'Enter' && matches.length > 0) {
            onPick(matches[0]);
            setSearch('');
          }
        }}
      />
      {matches.length > 0 && (
        <ul className="match-list" role="listbox" aria-label={label}>
          {matches.map((a) => (
            <li key={a.id}>
              <button
                type="button"
                role="option"
                aria-selected={a.id === selected}
                onClick={() => {
                  onPick(a);
                  setSearch('');
                }}
              >
                <strong>{a.iataCode}</strong> {a.name}
                <span className="hint">
                  {' '}
                  {a.cityName ?? a.municipality}, {a.isoCountry}
                </span>
              </button>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}

/**
 * Filters airports by a search text: exact IATA code first, then code
 * prefix, then name, city or municipality matches, each group in input order.
 *
 * @param airports - Airports in display order (e.g. larger cities first).
 * @param text - What the player typed; case and surrounding spaces are ignored.
 */
export function findAirports(airports: AirportInfo[], text: string): AirportInfo[] {
  const query = text.trim().toLowerCase();
  if (!query) {
    return [];
  }
  const code = (a: AirportInfo) => a.iataCode.toLowerCase();
  const exact = airports.filter((a) => code(a) === query);
  const prefix = airports.filter((a) => code(a) !== query && code(a).startsWith(query));
  const byText = airports.filter(
    (a) =>
      !code(a).startsWith(query) &&
      (a.name.toLowerCase().includes(query) ||
        (a.cityName ?? '').toLowerCase().includes(query) ||
        a.municipality.toLowerCase().includes(query)),
  );
  return [...exact, ...prefix, ...byText];
}
