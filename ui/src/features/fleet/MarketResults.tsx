import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';

/** Props of {@link MarketResults}. */
export type MarketResultsProps<Sort extends string> = {
  /** How many results match, in words; `undefined` while loading. */
  count: string | undefined;
  /** Orders to choose from; each has a text under `market.sort`. */
  sorts: Sort[];
  /** The current order. */
  sort: Sort;
  /** Called with a new order. */
  onSort: (sort: Sort) => void;
  /** Shown above the list, such as an error or a hint that nothing matches. */
  note?: ReactNode;
  /** The results, as list items. */
  children: ReactNode;
};

/** The results column of an aircraft market: the count, the order and a scrolling list. */
export function MarketResults<Sort extends string>({
  count,
  sorts,
  sort,
  onSort,
  note,
  children,
}: MarketResultsProps<Sort>) {
  const { t } = useTranslation('fleet');
  const sortLabel = (option: string) => t(`market.sort.${option}`);
  return (
    <section className="market-results">
      <div className="market-results-bar">
        <span role="status">{count}</span>
        <label className="inline-field">
          {t('market.sort.label')}
          <select value={sort} onChange={(event) => onSort(event.target.value as Sort)}>
            {sorts.map((option) => (
              <option key={option} value={option}>
                {sortLabel(option)}
              </option>
            ))}
          </select>
        </label>
      </div>
      {note}
      <ul className="market-list">{children}</ul>
    </section>
  );
}
