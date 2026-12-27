import { type ReactNode, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useLocale } from '../../hooks/useLocale';
import { formatCount } from '../../utils/format';
import { MoneyLimit } from './MoneyLimit';
import { NumberMenu } from './NumberMenu';
import { CENTS_PER_MILLION, CENTS_PER_THOUSAND } from './parseLimit';

/** Choices of the "at least this many seats" menu. */
const SEAT_CHOICES = [50, 100, 150, 200, 300, 400];
/** Choices of the "at least this range" menu, in km. */
const RANGE_CHOICES_KM = [2000, 4000, 6000, 8000, 10000, 13000];

/** The filters the new and the used aircraft have in common; `null` for any. */
export type CommonFilter = {
  /** Only types of this manufacturer. */
  manufacturer: string | null;
  /** Only types that can seat at least this many. */
  minSeats: number | null;
  /** Only types with at least this range. Unit: km. */
  minRangeKm: number | null;
  /** Highest price. Unit: cents. */
  maxPriceCents: number | null;
  /** Highest rent. Unit: cents per month. */
  maxRentCents: number | null;
};

/** Props of {@link MarketFilters}. */
export type MarketFiltersProps = {
  /** Every manufacturer, in the order to list them. */
  manufacturers: string[];
  /** The current filter. */
  filter: CommonFilter;
  /** Whether the filter, or one of the extra fields, leaves anything out. */
  isFiltering: boolean;
  /** Called with the changed fields. */
  onChange: (changed: Partial<CommonFilter>) => void;
  /** Called to clear every filter. */
  onReset: () => void;
  /** Extra fields below the manufacturer. */
  typeField?: ReactNode;
  /** Extra fields above the money limits. */
  children?: ReactNode;
};

/** The filter column of an aircraft market. Every change searches again at once. */
export function MarketFilters({
  manufacturers,
  filter,
  isFiltering,
  onChange,
  onReset,
  typeField,
  children,
}: MarketFiltersProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  // Clearing the filters gives the money fields a new key, which empties them.
  const [clearCount, setClearCount] = useState(0);

  return (
    <aside className="market-filters" aria-label={t('market.filters.title')}>
      <label className="field">
        <span>{t('manufacturer.label')}</span>
        <select
          value={filter.manufacturer ?? ''}
          onChange={(event) => onChange({ manufacturer: event.target.value || null })}
        >
          <option value="">{t('manufacturer.all')}</option>
          {manufacturers.map((name) => (
            <option key={name} value={name}>
              {name}
            </option>
          ))}
        </select>
      </label>
      {typeField}
      <NumberMenu
        label={t('market.filters.minSeats')}
        value={filter.minSeats}
        choices={SEAT_CHOICES}
        format={(seats) => formatCount(seats, locale)}
        onChange={(minSeats) => onChange({ minSeats })}
      />
      <NumberMenu
        label={t('market.filters.minRange')}
        value={filter.minRangeKm}
        choices={RANGE_CHOICES_KM}
        format={(km) => `${formatCount(km, locale)} km`}
        onChange={(minRangeKm) => onChange({ minRangeKm })}
      />
      {children}
      <MoneyLimit
        key={`price-${clearCount}`}
        label={t('market.filters.maxPrice')}
        cents={filter.maxPriceCents}
        centsPerUnit={CENTS_PER_MILLION}
        onChange={(maxPriceCents) => onChange({ maxPriceCents })}
      />
      <MoneyLimit
        key={`rent-${clearCount}`}
        label={t('market.filters.maxRent')}
        cents={filter.maxRentCents}
        centsPerUnit={CENTS_PER_THOUSAND}
        onChange={(maxRentCents) => onChange({ maxRentCents })}
      />
      <button
        type="button"
        disabled={!isFiltering}
        onClick={() => {
          setClearCount(clearCount + 1);
          onReset();
        }}
      >
        {t('market.filters.reset')}
      </button>
    </aside>
  );
}
