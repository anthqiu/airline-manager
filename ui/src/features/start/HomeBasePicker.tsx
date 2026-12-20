import { useTranslation } from 'react-i18next';
import type { AirportId } from '../../bindings/AirportId';
import { AirportSearch } from '../../components/AirportSearch';
import { useAirports } from '../../hooks/gameQueries';

/** Props of {@link HomeBasePicker}. */
export type HomeBasePickerProps = {
  /** The chosen airport. */
  value: AirportId;
  /** Called when the player picks another airport. */
  onChange: (airport: AirportId) => void;
};

/** Shows the chosen home base and a search to pick another airport that serves a city. */
export function HomeBasePicker({ value, onChange }: HomeBasePickerProps) {
  const { t } = useTranslation('start');
  const airports = useAirports();
  const chosen = airports.data?.find((a) => a.id === value);

  return (
    <div className="field">
      <span>{t('homeBase')}</span>
      <div className="chosen-airport">
        {chosen
          ? `${chosen.iataCode} · ${chosen.name} (${chosen.cityName ?? chosen.municipality}, ${chosen.isoCountry})`
          : '–'}
      </div>
      <AirportSearch
        airports={airports.data ?? []}
        label={t('searchAirport')}
        selected={value}
        onPick={(airport) => onChange(airport.id)}
      />
    </div>
  );
}
