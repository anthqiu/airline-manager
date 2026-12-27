import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftCatalog } from '../../bindings/AircraftCatalog';
import type { AircraftTypeId } from '../../bindings/AircraftTypeId';
import type { AirlineId } from '../../bindings/AirlineId';
import type { UsedListingView } from '../../bindings/UsedListingView';
import type { UsedMarketFilter } from '../../bindings/UsedMarketFilter';
import type { UsedMarketSort } from '../../bindings/UsedMarketSort';
import { ErrorNote } from '../../components/ErrorNote';
import { useUsedMarket } from '../../hooks/gameQueries';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import type { CabinDraft } from './useCabinDraft';
import { NO_FILTER, USED_SORTS } from './usedFilter';
import { UsedListingCard } from './UsedListingCard';
import { UsedMarketFilters } from './UsedMarketFilters';
import { UsedOrderPanel } from './UsedOrderPanel';

/** Results shown at first, and added by each "show more". */
const PAGE_SIZE = 40;

/** Props of {@link UsedMarket}. */
export type UsedMarketProps = {
  /** Aircraft types and contract terms. */
  catalog: AircraftCatalog;
  /** Every manufacturer, in the order to list them. */
  manufacturers: string[];
  /** The player's airline. */
  airline: AirlineId;
};

/**
 * The used aircraft market, laid out like a used-car site: filters on the
 * left, the matching aircraft on the right. A click opens an aircraft to buy
 * or lease it; going back returns to the same search.
 */
export function UsedMarket({ catalog, manufacturers, airline }: UsedMarketProps) {
  const { t } = useTranslation('fleet');
  const [filter, setFilter] = useState<UsedMarketFilter>(NO_FILTER);
  const [sort, setSort] = useState<UsedMarketSort>('price');
  const [limit, setLimit] = useState(PAGE_SIZE);
  const [opened, setOpened] = useState<UsedListingView | null>(null);
  // The cabin last ordered for each type, so more of the same take two clicks.
  const [cabins, setCabins] = useState<Partial<Record<AircraftTypeId, CabinDraft>>>({});
  const page = useUsedMarket(useDebouncedValue(filter), sort, limit);

  const openedType = opened && catalog.aircraftTypes[opened.id.aircraftType];
  if (opened && openedType) {
    return (
      <UsedOrderPanel
        listing={opened}
        type={openedType}
        terms={catalog.terms}
        airline={airline}
        initialCabin={cabins[openedType.id]}
        onBack={() => setOpened(null)}
        onOrdered={(cabin) => {
          setCabins({ ...cabins, [openedType.id]: cabin });
          setOpened(null);
        }}
      />
    );
  }

  return (
    <div className="used-market">
      <UsedMarketFilters
        types={catalog.aircraftTypes}
        manufacturers={manufacturers}
        filter={filter}
        onChange={(changed) => {
          setFilter(changed);
          setLimit(PAGE_SIZE);
        }}
      />
      <section className="used-results">
        <div className="used-results-bar">
          <span role="status">{page.data && t('used.count', { count: page.data.total })}</span>
          <label className="inline-field">
            {t('used.sort.label')}
            <select
              value={sort}
              onChange={(event) => setSort(event.target.value as UsedMarketSort)}
            >
              {USED_SORTS.map((option) => (
                <option key={option} value={option}>
                  {t(`used.sort.${option}`)}
                </option>
              ))}
            </select>
          </label>
        </div>
        {page.isError && <ErrorNote error={page.error} />}
        {page.data?.total === 0 && <p className="hint">{t('used.empty')}</p>}
        <ul className="used-list">
          {page.data?.listings.map((listing) => (
            <UsedListingCard
              key={Object.values(listing.id).join('-')}
              listing={listing}
              type={catalog.aircraftTypes[listing.id.aircraftType]}
              onOpen={() => setOpened(listing)}
            />
          ))}
          {page.data && page.data.listings.length < page.data.total && (
            <li>
              <button type="button" onClick={() => setLimit(limit + PAGE_SIZE)}>
                {t('used.more')}
              </button>
            </li>
          )}
        </ul>
      </section>
    </div>
  );
}
