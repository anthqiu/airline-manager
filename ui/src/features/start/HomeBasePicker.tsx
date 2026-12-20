import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import { useAirports } from '../../hooks/gameQueries';

/** Matches shown at most while searching. */
const MAX_MATCHES = 8;

/** Props of {@link HomeBasePicker}. */
export type HomeBasePickerProps = {
  /** The chosen airport. */
  value: AirportId;
  /** Called when the player picks another airport. */
  onChange: (airport: AirportId) => void;
};

/**
 * Searchable airport picker for the home base. Only airports that serve a
 * city are offered; larger cities come first.
 */
export function HomeBasePicker({ value, onChange }: HomeBasePickerProps) {
  const { t } = useTranslation('start');
  const airports = useAirports();
  const [search, setSearch] = useState('');

  const candidates = useMemo(
    () =>
      (airports.data ?? [])
        .filter((a) => a.city !== null)
        .sort((a, b) => (b.cityPopulationThousands ?? 0) - (a.cityPopulationThousands ?? 0)),
    [airports.data],
  );
  const matches = useMemo(() => {
    const query = search.trim().toLowerCase();
    if (!query) {
      return [];
    }
    return candidates
      .filter(
        (a) =>
          a.iataCode.toLowerCase() === query ||
          a.name.toLowerCase().includes(query) ||
          (a.cityName ?? '').toLowerCase().includes(query) ||
          a.municipality.toLowerCase().includes(query),
      )
      .sort(
        (a, b) =>
          Number(b.iataCode.toLowerCase() === query) - Number(a.iataCode.toLowerCase() === query),
      )
      .slice(0, MAX_MATCHES);
  }, [candidates, search]);
  const chosen = candidates.find((a) => a.id === value);

  return (
    <div className="field">
      <span>{t('homeBase')}</span>
      <div className="chosen-airport">
        {chosen
          ? `${chosen.iataCode} · ${chosen.name} (${chosen.cityName ?? chosen.municipality}, ${chosen.isoCountry})`
          : '–'}
      </div>
      <input
        type="search"
        placeholder={t('searchAirport')}
        aria-label={t('searchAirport')}
        value={search}
        onChange={(event) => setSearch(event.target.value)}
      />
      {matches.length > 0 && (
        <ul className="match-list" role="listbox" aria-label={t('homeBase')}>
          {matches.map((a) => (
            <li key={a.id}>
              <button
                type="button"
                role="option"
                aria-selected={a.id === value}
                onClick={() => {
                  onChange(a.id);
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
