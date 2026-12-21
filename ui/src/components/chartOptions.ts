import type { EChartsCoreOption } from 'echarts/core';

/** Colours of chart series, in order; readable on the dark background. */
export const SERIES_COLORS = [
  '#58a6ff',
  '#f0883e',
  '#3fb950',
  '#d2a8ff',
  '#f2cc60',
  '#39c5cf',
  '#f778ba',
  '#b1bac4',
] as const;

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

/** One index of a {@link forecastOption} chart. */
export type ForecastSeries = {
  /** Legend name. */
  name: string;
  /** Past values, oldest first. */
  history: number[];
  /** Expected values of the months ahead. */
  expected: number[];
  /** Lower edge of the uncertainty band, one per month ahead. */
  low: number[];
  /** Upper edge of the uncertainty band, one per month ahead. */
  high: number[];
};

/** One entry ECharts passes to an axis tooltip formatter. */
type TooltipParam = {
  seriesName?: string;
  marker?: string;
  value?: unknown;
  axisValueLabel?: string;
};

/**
 * Tooltip of a forecast chart: the month, then one row per series name with
 * the first numeric value among the lines drawn for it.
 */
function forecastTooltip(params: unknown, formatValue: (value: number) => string): string {
  const list = (Array.isArray(params) ? params : [params]) as TooltipParam[];
  const escape = (text: string) =>
    text.replace(
      /[&<>"]/g,
      (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c] ?? c,
    );
  const seen = new Set<string>();
  const rows: string[] = [];
  for (const p of list) {
    const name = p.seriesName ?? '';
    if (typeof p.value !== 'number' || seen.has(name)) continue;
    seen.add(name);
    rows.push(
      `${p.marker ?? ''}${escape(name)} <strong style="float:right;margin-left:16px">${escape(formatValue(p.value))}</strong>`,
    );
  }
  return [escape(list[0]?.axisValueLabel ?? ''), ...rows].join('<br/>');
}

/**
 * Builds a chart option for indices with a past and a forecast: a solid line
 * for the history, a dashed line for the expected path and a shaded band
 * between the low and high edges.
 *
 * @param historyMonths - Labels of the past months.
 * @param forecastMonths - Labels of the months ahead.
 * @param series - The indices to draw.
 * @param formatValue - Formats axis labels and tooltip values.
 * @param options - `showBands` draws the uncertainty bands (default true);
 * `baseline` draws a dotted reference line at that value.
 * @returns An ECharts option with the dark-screen styling.
 */
export function forecastOption(
  historyMonths: string[],
  forecastMonths: string[],
  series: ForecastSeries[],
  formatValue: (value: number) => string,
  options: { showBands?: boolean; baseline?: number } = {},
): EChartsCoreOption {
  const { showBands = true, baseline } = options;
  const past = historyMonths.length;
  const ahead = forecastMonths.length;
  const gap = (n: number) => Array<null>(Math.max(0, n)).fill(null);
  const color = (i: number) => SERIES_COLORS[i % SERIES_COLORS.length];
  const drawn = series.flatMap((s, i) => {
    const last = s.history.length > 0 ? [s.history[s.history.length - 1]] : [];
    const lines = [
      {
        name: s.name,
        type: 'line',
        data: [...s.history, ...gap(ahead)],
        showSymbol: false,
        lineStyle: { color: color(i) },
        itemStyle: { color: color(i) },
        ...(i === 0 &&
          baseline !== undefined && {
            markLine: {
              symbol: 'none',
              silent: true,
              label: { show: false },
              lineStyle: { color: TEXT_COLOR, type: 'dotted' },
              data: [{ yAxis: baseline }],
            },
          }),
      },
      {
        name: s.name,
        type: 'line',
        data: [...gap(past - last.length), ...last, ...s.expected],
        showSymbol: false,
        lineStyle: { color: color(i), type: 'dashed' },
        itemStyle: { color: color(i) },
        tooltip: { show: true },
      },
    ];
    if (!showBands) {
      return lines;
    }
    const stack = `band-${i}`;
    return [
      ...lines,
      {
        name: s.name,
        type: 'line',
        stack,
        data: [...gap(past), ...s.low],
        showSymbol: false,
        lineStyle: { opacity: 0 },
        tooltip: { show: false },
        silent: true,
      },
      {
        name: s.name,
        type: 'line',
        stack,
        data: [...gap(past), ...s.high.map((h, k) => h - s.low[k])],
        showSymbol: false,
        lineStyle: { opacity: 0 },
        areaStyle: { color: color(i), opacity: 0.15 },
        tooltip: { show: false },
        silent: true,
      },
    ];
  });
  return {
    backgroundColor: 'transparent',
    textStyle: { color: TEXT_COLOR },
    grid: { left: 8, right: 16, top: 32, bottom: 8, containLabel: true },
    legend: {
      top: 0,
      data: series.map((s, i) => ({ name: s.name, itemStyle: { color: color(i) } })),
      textStyle: { color: TEXT_COLOR },
    },
    tooltip: {
      trigger: 'axis',
      // Each series is drawn as several lines (history, forecast, band);
      // list one row per series name, from the first line with a value.
      formatter: (params: unknown) => forecastTooltip(params, formatValue),
    },
    xAxis: {
      type: 'category',
      data: [...historyMonths, ...forecastMonths],
      axisLine: { lineStyle: { color: GRID_COLOR } },
      axisLabel: { color: TEXT_COLOR },
    },
    yAxis: {
      type: 'value',
      scale: true,
      splitLine: { lineStyle: { color: GRID_COLOR } },
      axisLabel: { color: TEXT_COLOR, formatter: formatValue },
    },
    series: drawn,
  };
}
