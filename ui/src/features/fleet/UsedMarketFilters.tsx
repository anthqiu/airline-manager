import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { UsedMarketFilter } from '../../bindings/UsedMarketFilter';
import { MarketFilters } from './MarketFilters';
import { NumberMenu } from './NumberMenu';
import { changeFilter, isFiltering, NO_FILTER } from './usedFilter';

/** Choices of the "at most this age" menu, in years. */
const AGE_CHOICES_YEARS = [3, 5, 8, 12, 16, 20, 25];
/** Choices of the "no check for" menu, in months. */
const CHECK_CHOICES_TURNS = [3, 6, 12, 18];

/** Props of {@link UsedMarketFilters}. */
export type UsedMarketFiltersProps = {
  /** The catalogue's types, for the type menu. */
  types: AircraftTypeInfo[];
  /** Every manufacturer, in the order to list them. */
  manufacturers: string[];
  /** The current filter. */
  filter: UsedMarketFilter;
  /** Called with a changed filter. */
  onChange: (filter: UsedMarketFilter) => void;
};

/** The filters of the used market: the common ones plus the type, the age and the checks. */
export function UsedMarketFilters({
  types,
  manufacturers,
  filter,
  onChange,
}: UsedMarketFiltersProps) {
  const { t } = useTranslation('fleet');
  const listedTypes = types
    .filter((type) => filter.manufacturer === null || type.manufacturer === filter.manufacturer)
    .sort((a, b) => a.name.localeCompare(b.name));

  return (
    <MarketFilters
      manufacturers={manufacturers}
      filter={filter}
      isFiltering={isFiltering(filter)}
      onChange={(changed) => onChange(changeFilter(filter, changed, types))}
      onReset={() => onChange(NO_FILTER)}
      typeField={
        <NumberMenu
          label={t('market.filters.type')}
          value={filter.aircraftType}
          choices={listedTypes.map((type) => type.id)}
          format={(id) => types.find((type) => type.id === id)?.name ?? ''}
          onChange={(aircraftType) => onChange({ ...filter, aircraftType })}
        />
      }
    >
      <NumberMenu
        label={t('market.filters.maxAge')}
        value={filter.maxAgeYears}
        choices={AGE_CHOICES_YEARS}
        format={(years) => t('ageYears', { years })}
        onChange={(maxAgeYears) => onChange({ ...filter, maxAgeYears })}
      />
      <NumberMenu
        label={t('market.filters.minCheck')}
        value={filter.minCheckInTurns}
        choices={CHECK_CHOICES_TURNS}
        format={(count) => t('months', { count })}
        onChange={(minCheckInTurns) => onChange({ ...filter, minCheckInTurns })}
      />
    </MarketFilters>
  );
}
