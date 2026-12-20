import type { EChartsCoreOption } from 'echarts/core';

/** Colours of chart series, in order; readable on the dark background. */
export const SERIES_COLORS = ['#58a6ff', '#f0883e', '#3fb950', '#d2a8ff', '#f2cc60'] as const;

const TEXT_COLOR = '#8ba2b8';
const POSITIVE_COLOR = '#3fb950';
const NEGATIVE_COLOR = '#f85149';
const GRID_COLOR = 'rgba(255, 255, 255, 0.08)';

/** One series of a {@link timeSeriesOption} chart. */
export type TimeSeries = {
  /** Legend name. */
  name: string;
  /** One value per category. */
  values: number[];
  /** Line (default) or bars; bars are coloured by sign. */
  kind?: 'line' | 'bar';
};

/**
 * Builds a chart option for monthly series sharing one value axis.
 *
 * @param categories - Labels of the x axis, one per month.
 * @param series - The series to draw.
 * @param formatValue - Formats axis labels and tooltip values.
 * @returns An ECharts option with the dark-screen styling.
 */
export function timeSeriesOption(
  categories: string[],
  series: TimeSeries[],
  formatValue: (value: number) => string,
): EChartsCoreOption {
  return {
    backgroundColor: 'transparent',
    color: [...SERIES_COLORS],
    textStyle: { color: TEXT_COLOR },
    grid: { left: 8, right: 16, top: 32, bottom: 8, containLabel: true },
    legend: { top: 0, textStyle: { color: TEXT_COLOR } },
    tooltip: {
      trigger: 'axis',
      valueFormatter: (value: unknown) => (typeof value === 'number' ? formatValue(value) : ''),
    },
    xAxis: {
      type: 'category',
      data: categories,
      axisLine: { lineStyle: { color: GRID_COLOR } },
      axisLabel: { color: TEXT_COLOR },
    },
    yAxis: {
      type: 'value',
      splitLine: { lineStyle: { color: GRID_COLOR } },
      axisLabel: { color: TEXT_COLOR, formatter: formatValue },
    },
    series: series.map((s) => ({
      name: s.name,
      type: s.kind ?? 'line',
      data: s.values,
      showSymbol: categories.length < 24,
      // Bars show gains and losses: green above zero, red below.
      ...(s.kind === 'bar' && {
        itemStyle: {
          color: (params: { value: unknown }) =>
            typeof params.value === 'number' && params.value < 0 ? NEGATIVE_COLOR : POSITIVE_COLOR,
        },
      }),
    })),
  };
}
