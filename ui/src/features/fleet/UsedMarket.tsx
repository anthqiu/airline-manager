import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftCatalog } from '../../bindings/AircraftCatalog';
import type { UsedMarketFilter } from '../../bindings/UsedMarketFilter';
import type { UsedMarketSort } from '../../bindings/UsedMarketSort';
import { ErrorNote } from '../../components/ErrorNote';
import { useUsedMarket } from '../../hooks/gameQueries';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import { type AircraftOffer, usedOffer } from './aircraftOffer';
import { MarketResults } from './MarketResults';
import { NO_FILTER, USED_SORTS } from './usedFilter';
import { UsedListingCard } from './UsedListingCard';
import { UsedMarketFilters } from './UsedMarketFilters';

/** Results shown at first, and added by each "show more". */
const PAGE_SIZE = 40;

/** Props of {@link UsedMarket}. */
export type UsedMarketProps = {
  /** Aircraft types and contract terms. */
  catalog: AircraftCatalog;
  /** Every manufacturer, in the order to list them. */
  manufacturers: string[];
  /** Opens an aircraft to buy or lease it. */
  onOpen: (offer: AircraftOffer) => void;
};

/**
 * The used aircraft market, laid out like a used-car site: filters on the
 * left, the matching aircraft on the right.
 */
export function UsedMarket({ catalog, manufacturers, onOpen }: UsedMarketProps) {
  const { t } = useTranslation('fleet');
  const [filter, setFilter] = useState<UsedMarketFilter>(NO_FILTER);
  const [sort, setSort] = useState<UsedMarketSort>('price');
  const [limit, setLimit] = useState(PAGE_SIZE);
  const page = useUsedMarket(useDebouncedValue(filter), sort, limit);

  return (
    <div className="aircraft-market">
      <UsedMarketFilters
        types={catalog.aircraftTypes}
        manufacturers={manufacturers}
        filter={filter}
        onChange={(changed) => {
          setFilter(changed);
          setLimit(PAGE_SIZE);
        }}
      />
      <MarketResults
        count={page.data && t('market.count', { count: page.data.total })}
        sorts={USED_SORTS}
        sort={sort}
        onSort={setSort}
        note={
          <>
            {page.isError && <ErrorNote error={page.error} />}
            {page.data?.total === 0 && <p className="hint">{t('market.empty')}</p>}
          </>
        }
      >
        {page.data?.listings.map((listing) => {
          const type = catalog.aircraftTypes[listing.id.aircraftType];
          return (
            <UsedListingCard
              key={Object.values(listing.id).join('-')}
              listing={listing}
              type={type}
              onOpen={() => onOpen(usedOffer(listing, type, catalog.terms))}
            />
          );
        })}
        {page.data && page.data.listings.length < page.data.total && (
          <li>
            <button type="button" onClick={() => setLimit(limit + PAGE_SIZE)}>
              {t('market.more')}
            </button>
          </li>
        )}
      </MarketResults>
    </div>
  );
}
