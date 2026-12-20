import { useTranslation } from 'react-i18next';
import { MAP_COLORS } from './mapStyle';
import { ROUTE_PROFIT_COLORS } from './routeStyle';

/** Explains the map's dot sizes, route colours and line widths. */
export function MapLegend() {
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
    </div>
  );
}
