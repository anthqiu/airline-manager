import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { UsedMarketFilter } from '../../bindings/UsedMarketFilter';
import { useLocale } from '../../hooks/useLocale';
import { formatCount } from '../../utils/format';
import { isFiltering, NO_FILTER, parseLimit, withManufacturer } from './usedFilter';

/** Choices of the "at least this many seats" menu. */
const SEAT_CHOICES = [50, 100, 150, 200, 300, 400];
/** Choices of the "at least this range" menu, in km. */
const RANGE_CHOICES_KM = [2000, 4000, 6000, 8000, 10000, 13000];
/** Choices of the "at most this age" menu, in years. */
const AGE_CHOICES_YEARS = [3, 5, 8, 12, 16, 20, 25];
/** Choices of the "no check for" menu, in months. */
const CHECK_CHOICES_TURNS = [3, 6, 12, 18];
/** Cents in $1 million, the unit prices are typed in. */
const CENTS_PER_MILLION = 100_000_000;
/** Cents in $1 thousand, the unit rents are typed in. */
const CENTS_PER_THOUSAND = 100_000;

/** Props of {@link UsedMarketFilters}. */
export type UsedMarketFiltersProps = {
  /** The catalogue's types, for the manufacturer and type menus. */
  types: AircraftTypeInfo[];
  /** Every manufacturer, in the order to list them. */
  manufacturers: string[];
  /** The current filter. */
  filter: UsedMarketFilter;
  /** Called with a changed filter. */
  onChange: (filter: UsedMarketFilter) => void;
};

/** The filter column of the used market. Every change searches again at once. */
export function UsedMarketFilters({
  types,
  manufacturers,
  filter,
  onChange,
}: UsedMarketFiltersProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  // Clearing the filters gives the money fields a new key, which empties them.
  const [clearCount, setClearCount] = useState(0);
  const listedTypes = types
    .filter((type) => filter.manufacturer === null || type.manufacturer === filter.manufacturer)
    .sort((a, b) => a.name.localeCompare(b.name));

  return (
    <aside className="used-filters" aria-label={t('used.filters.title')}>
      <label className="field">
        <span>{t('manufacturer.label')}</span>
        <select
          value={filter.manufacturer ?? ''}
          onChange={(event) =>
            onChange(withManufacturer(filter, event.target.value || null, types))
          }
        >
          <option value="">{t('manufacturer.all')}</option>
          {manufacturers.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
      </label>
      <NumberMenu
        label={t('used.filters.type')}
        value={filter.aircraftType}
        choices={listedTypes.map((type) => type.id)}
        format={(id) => types.find((type) => type.id === id)?.name ?? ''}
        onChange={(aircraftType) => onChange({ ...filter, aircraftType })}
      />
      <NumberMenu
        label={t('used.filters.minSeats')}
        value={filter.minSeats}
        choices={SEAT_CHOICES}
        format={(seats) => formatCount(seats, locale)}
        onChange={(minSeats) => onChange({ ...filter, minSeats })}
      />
      <NumberMenu
        label={t('used.filters.minRange')}
        value={filter.minRangeKm}
        choices={RANGE_CHOICES_KM}
        format={(km) => `${formatCount(km, locale)} km`}
        onChange={(minRangeKm) => onChange({ ...filter, minRangeKm })}
      />
      <NumberMenu
        label={t('used.filters.maxAge')}
        value={filter.maxAgeYears}
        choices={AGE_CHOICES_YEARS}
        format={(years) => t('ageYears', { years })}
        onChange={(maxAgeYears) => onChange({ ...filter, maxAgeYears })}
      />
      <NumberMenu
        label={t('used.filters.minCheck')}
        value={filter.minCheckInTurns}
        choices={CHECK_CHOICES_TURNS}
        format={(count) => t('months', { count })}
        onChange={(minCheckInTurns) => onChange({ ...filter, minCheckInTurns })}
      />
      <MoneyLimit
        key={`price-${clearCount}`}
        label={t('used.filters.maxPrice')}
        cents={filter.maxPriceCents}
        centsPerUnit={CENTS_PER_MILLION}
        onChange={(maxPriceCents) => onChange({ ...filter, maxPriceCents })}
      />
      <MoneyLimit
        key={`rent-${clearCount}`}
        label={t('used.filters.maxRent')}
        cents={filter.maxRentCents}
        centsPerUnit={CENTS_PER_THOUSAND}
        onChange={(maxRentCents) => onChange({ ...filter, maxRentCents })}
      />
      <button
        type="button"
        disabled={!isFiltering(filter)}
        onClick={() => {
          setClearCount(clearCount + 1);
          onChange(NO_FILTER);
        }}
      >
        {t('used.filters.reset')}
      </button>
    </aside>
  );
}

/** Props of {@link NumberMenu}. */
type NumberMenuProps = {
  label: string;
  /** The chosen number; `null` for any. */
  value: number | null;
  choices: number[];
  format: (value: number) => string;
  onChange: (value: number | null) => void;
};

/** A drop-down of numbers with "any" on top. */
function NumberMenu({ label, value, choices, format, onChange }: NumberMenuProps) {
  const { t } = useTranslation('fleet');
  return (
    <label className="field">
      <span>{label}</span>
      <select
        value={value ?? ''}
        onChange={(event) =>
          onChange(event.target.value === '' ? null : Number(event.target.value))
        }
      >
        <option value="">{t('used.filters.any')}</option>
        {choices.map((choice) => (
          <option key={choice} value={choice}>
            {format(choice)}
          </option>
        ))}
      </select>
    </label>
  );
}

/** Props of {@link MoneyLimit}. */
type MoneyLimitProps = {
  label: string;
  /** The limit the field starts with; `null` for none. */
  cents: number | null;
  /** Cents in one of the units the player types. */
  centsPerUnit: number;
  onChange: (cents: number | null) => void;
};

/** A number field for the most the player wants to pay; empty for no limit. */
function MoneyLimit({ label, cents, centsPerUnit, onChange }: MoneyLimitProps) {
  const { t } = useTranslation('fleet');
  // Keeps what is typed, such as "12." on the way to "12.5".
  const [text, setText] = useState(cents === null ? '' : String(cents / centsPerUnit));
  return (
    <label className="field">
      <span>{label}</span>
      <input
        type="number"
        min={0}
        step="any"
        placeholder={t('used.filters.any')}
        value={text}
        onChange={(event) => {
          setText(event.target.value);
          onChange(parseLimit(event.target.value, centsPerUnit));
        }}
      />
    </label>
  );
}
