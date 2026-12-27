import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftCatalog } from '../../bindings/AircraftCatalog';
import { type AircraftOffer, newOffer } from './aircraftOffer';
import { MarketFilters } from './MarketFilters';
import { MarketResults } from './MarketResults';
import { findNewTypes, NEW_SORTS, type NewSort, NO_NEW_FILTER } from './newFilter';
import { NewTypeCard } from './NewTypeCard';
import { isFiltering } from './usedFilter';

/** Props of {@link NewMarket}. */
export type NewMarketProps = {
  /** Aircraft types and contract terms. */
  catalog: AircraftCatalog;
  /** Every manufacturer, in the order to list them. */
  manufacturers: string[];
  /** Opens a type to buy or lease it. */
  onOpen: (offer: AircraftOffer) => void;
};

/**
 * The types that can be ordered new, laid out like the used market: filters
 * on the left, the matching types on the right.
 */
export function NewMarket({ catalog, manufacturers, onOpen }: NewMarketProps) {
  const { t } = useTranslation('fleet');
  const [filter, setFilter] = useState(NO_NEW_FILTER);
  const [sort, setSort] = useState<NewSort>('price');
  const types = useMemo(
    () => findNewTypes(catalog.aircraftTypes, filter, sort),
    [catalog, filter, sort],
  );
  return (
    <div className="aircraft-market">
      <MarketFilters
        manufacturers={manufacturers}
        filter={filter}
        isFiltering={isFiltering(filter)}
        onChange={(changed) => setFilter({ ...filter, ...changed })}
        onReset={() => setFilter(NO_NEW_FILTER)}
      />
      <MarketResults
        count={t('market.countTypes', { count: types.length })}
        sorts={NEW_SORTS}
        sort={sort}
        onSort={setSort}
        note={types.length === 0 && <p className="hint">{t('market.emptyTypes')}</p>}
      >
        {types.map((type) => (
          <NewTypeCard key={type.id} type={type} onOpen={() => onOpen(newOffer(type, catalog))} />
        ))}
      </MarketResults>
    </div>
  );
}
