import { useMemo } from 'react';
import { useTranslation } from 'react-i18next';
import { EChart } from '../../components/EChart';
import { timeSeriesOption } from '../../components/chartOptions';
import { useLocale } from '../../hooks/useLocale';
import { formatDecimal } from '../../utils/format';

/** One curve of a {@link SeasonChart}. */
export type SeasonChartCurve = {
  /** Legend name, already translated. */
  name: string;
  /** Demand multiplier of each month, January first. */
  factors: number[];
};

/** Props of {@link SeasonChart}. */
export type SeasonChartProps = {
  /** The curves to draw. */
  curves: SeasonChartCurve[];
  /** Accessible description of the chart. */
  label: string;
  /** Height in CSS pixels. */
  height?: number;
};

/**
 * Draws season curves: the demand multiplier of each calendar month
 * (1.00 = an average month).
 */
export function SeasonChart({ curves, label, height = 200 }: SeasonChartProps) {
  const { t } = useTranslation('economy');
  const locale = useLocale();
  const option = useMemo(() => {
    const base = timeSeriesOption(
      Array.from({ length: 12 }, (_, i) => t('monthShort', { month: i + 1 })),
      curves.map((c) => ({ name: c.name, values: c.factors })),
      (value) => formatDecimal(value, locale),
    );
    // Factors sit around 1.0; an axis from zero would flatten the curves.
    return {
      ...base,
      grid: { ...(base.grid as object), top: 52 },
      yAxis: {
        ...(base.yAxis as object),
        scale: true,
        name: t('seasonAxis'),
        nameTextStyle: { align: 'left' },
      },
    };
  }, [curves, t, locale]);
  return <EChart option={option} label={label} height={height} />;
}
