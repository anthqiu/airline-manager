import { useTranslation } from 'react-i18next';
import { useLocale } from '../../hooks/useLocale';
import { formatPercentBp } from '../../utils/format';

/** Differences smaller than this count as the average price. Unit: basis points. */
const AVERAGE_WITHIN_BP = 50;

/** Props of {@link PriceComparison}. */
export type PriceComparisonProps = {
  /** Price against the average of its type and age, in basis points. */
  differenceBp: number;
};

/** Says whether a used aircraft is cheap or dear for its age. */
export function PriceComparison({ differenceBp }: PriceComparisonProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  if (Math.abs(differenceBp) < AVERAGE_WITHIN_BP) {
    return <span className="hint">{t('market.average')}</span>;
  }
  const percent = formatPercentBp(Math.abs(differenceBp), locale, 0);
  return differenceBp < 0 ? (
    <span className="market-cheaper">{t('market.cheaper', { percent })}</span>
  ) : (
    <span className="hint">{t('market.dearer', { percent })}</span>
  );
}
