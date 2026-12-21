import { useTranslation } from 'react-i18next';
import { MAP_COLORS, RIVAL_ROUTE_STYLE } from './mapStyle';
import { ROUTE_PROFIT_COLORS } from './routeStyle';

/** Props of {@link MapLegend}. */
export type MapLegendProps = {
  /** Whether other airlines' routes are drawn, so the legend lists them. */
  isShowingRivals?: boolean;
};

/** Explains the map's dot sizes, route colours and line widths. */
export function MapLegend({ isShowingRivals = false }: MapLegendProps) {
  const { t } = useTranslation('map');
  const dot = (color: string, size: number) => (
    <span className="legend-dot" style={{ background: color, width: size, height: size }} />
  );
  const line = (color: string, width: number) => (
    <span className="legend-line" style={{ background: color, height: width }} />
  );
  return (
    <div className="map-legend" aria-label={t('legend.title')}>
      <div>
        {dot(MAP_COLORS.airportTop, 10)}
        {t('legend.worldTop')}
      </div>
      <div>
        {dot(MAP_COLORS.airportMajor, 7)}
        {t('legend.worldMajor')}
      </div>
      <div>
        {dot(MAP_COLORS.airportMinor, 4)}
        {t('legend.other')}
      </div>
      <div>
        {dot(MAP_COLORS.airport, 9)}
        {t('legend.network')}
      </div>
      <div>
        {line(ROUTE_PROFIT_COLORS.profit, 3)}
        {t('legend.profit')}
      </div>
      <div>
        {line(ROUTE_PROFIT_COLORS.loss, 3)}
        {t('legend.loss')}
      </div>
      <div>
        {line(ROUTE_PROFIT_COLORS.none, 3)}
        {t('legend.none')}
      </div>
      <div>
        <span className="legend-widths">
          {line(ROUTE_PROFIT_COLORS.none, 1)}
          {line(ROUTE_PROFIT_COLORS.none, 3)}
          {line(ROUTE_PROFIT_COLORS.none, 6)}
        </span>
        {t('legend.width')}
      </div>
      {isShowingRivals && (
        <div>
          <span style={{ opacity: RIVAL_ROUTE_STYLE.opacity * 2 }}>
            {line(MAP_COLORS.rivalRoute, 2)}
          </span>
          {t('legend.rivals')}
        </div>
      )}
    </div>
  );
}
