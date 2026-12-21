import { BarChart, LineChart } from 'echarts/charts';
import {
  GridComponent,
  LegendComponent,
  MarkLineComponent,
  TooltipComponent,
} from 'echarts/components';
import * as echarts from 'echarts/core';
import { CanvasRenderer } from 'echarts/renderers';
import { useEffect, useRef } from 'react';

echarts.use([
  LineChart,
  BarChart,
  GridComponent,
  LegendComponent,
  MarkLineComponent,
  TooltipComponent,
  CanvasRenderer,
]);

/** Props of {@link EChart}. */
export type EChartProps = {
  /** Full chart option; replaced (not merged) when it changes. */
  option: echarts.EChartsCoreOption;
  /** Height in CSS pixels; the width follows the container. */
  height?: number;
  /** Accessible description of the chart. */
  label: string;
};

/**
 * Renders an Apache ECharts chart and keeps it sized to its container.
 *
 * @remarks
 * Only the line and bar charts (with mark lines) are registered, to keep the bundle small.
 * Build options with the helpers in `chartOptions.ts`.
 */
export function EChart({ option, height = 240, label }: EChartProps) {
  const containerRef = useRef<HTMLDivElement>(null);
  const chartRef = useRef<echarts.ECharts | null>(null);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) {
      return;
    }
    const chart = echarts.init(container, undefined, { renderer: 'canvas' });
    chartRef.current = chart;
    const observer = new ResizeObserver(() => chart.resize());
    observer.observe(container);
    return () => {
      observer.disconnect();
      chart.dispose();
      chartRef.current = null;
    };
  }, []);

  useEffect(() => {
    chartRef.current?.setOption(option, true);
  }, [option]);

  return (
    <div ref={containerRef} className="chart" style={{ height }} role="img" aria-label={label} />
  );
}
