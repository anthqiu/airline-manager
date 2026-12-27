import type { ReactNode } from 'react';
import { useTranslation } from 'react-i18next';
import { useLocale } from '../../hooks/useLocale';
import type { MapLayer } from '../../stores/uiStore';
import { formatCount } from '../../utils/format';
import { MAP_COLORS, RIVAL_ROUTE_STYLE } from './mapStyle';
import { ROUTE_PROFIT_COLORS } from './routeStyle';
import {
  DEMAND_RADIUS_PX,
  FLIGHT_COLORS,
  SUPPLY_COLORS,
  SUPPLY_ORDER,
  busyColor,
} from './trafficStyle';

/** Lowest value of each level from the core, for the airport view's legend. */
export type LevelBounds = {
  /** Weekly take-offs and landings, by dot colour. */
  busy: number[];
  /** Monthly demand, by dot size. */
  demand: number[];
};

/** Props of {@link MapLegend}. */
export type MapLegendProps = {
  /** What the map shows. */
  layer: MapLayer;
  /** Whether other airlines' routes or flights are drawn, so the legend lists them. */
  isShowingRivals?: boolean;
  /** Bounds of the airport view's levels, once loaded. */
  bounds?: LevelBounds | null;
  /** Whether links from a selected airport are drawn. */
  hasLinks?: boolean;
};

const dot = (color: string, size: number) => (
  <span className="legend-dot" style={{ background: color, width: size, height: size }} />
);
const line = (color: string, width: number) => (
  <span className="legend-line" style={{ background: color, height: width }} />
);

/** Explains the dots, lines and aircraft of what the map shows. */
export function MapLegend({
  layer,
  isShowingRivals = false,
  bounds = null,
  hasLinks = false,
}: MapLegendProps) {
  const { t } = useTranslation('map');
  return (
    <div className="map-legend" aria-label={t('legend.title')}>
      {layer === 'airports' ? (
        <TrafficLegend bounds={bounds} hasLinks={hasLinks} />
      ) : (
        <>
          <Entry mark={dot(MAP_COLORS.airportTop, 10)}>{t('legend.worldTop')}</Entry>
          <Entry mark={dot(MAP_COLORS.airportMajor, 7)}>{t('legend.worldMajor')}</Entry>
          <Entry mark={dot(MAP_COLORS.airportMinor, 4)}>{t('legend.other')}</Entry>
          <Entry mark={dot(MAP_COLORS.airport, 9)}>{t('legend.network')}</Entry>
          {layer === 'routes' ? (
            <RouteLegend isShowingRivals={isShowingRivals} />
          ) : (
            <>
              <Entry mark={dot(FLIGHT_COLORS.own, 9)}>{t('legend.ownFlight')}</Entry>
              {isShowingRivals && (
                <Entry mark={dot(FLIGHT_COLORS.rival, 9)}>{t('legend.rivalFlight')}</Entry>
              )}
              <Entry mark={line(FLIGHT_COLORS.selected, 2.5)}>{t('legend.track')}</Entry>
            </>
          )}
        </>
      )}
    </div>
  );
}

function Entry({ mark, children }: { mark: ReactNode; children: ReactNode }) {
  return (
    <div>
      {mark}
      {children}
    </div>
  );
}

function RouteLegend({ isShowingRivals }: { isShowingRivals: boolean }) {
  const { t } = useTranslation('map');
  return (
    <>
      <Entry mark={line(ROUTE_PROFIT_COLORS.profit, 3)}>{t('legend.profit')}</Entry>
      <Entry mark={line(ROUTE_PROFIT_COLORS.loss, 3)}>{t('legend.loss')}</Entry>
      <Entry mark={line(ROUTE_PROFIT_COLORS.none, 3)}>{t('legend.none')}</Entry>
      <Entry
        mark={
          <span className="legend-widths">
            {line(ROUTE_PROFIT_COLORS.none, 1)}
            {line(ROUTE_PROFIT_COLORS.none, 3)}
            {line(ROUTE_PROFIT_COLORS.none, 6)}
          </span>
        }
      >
        {t('legend.width')}
      </Entry>
      {isShowingRivals && (
        <Entry
          mark={
            <span style={{ opacity: RIVAL_ROUTE_STYLE.opacity * 2 }}>
              {line(MAP_COLORS.rivalRoute, 2)}
            </span>
          }
        >
          {t('legend.rivals')}
        </Entry>
      )}
    </>
  );
}

function TrafficLegend({ bounds, hasLinks }: { bounds: LevelBounds | null; hasLinks: boolean }) {
  const { t } = useTranslation('map');
  const locale = useLocale();
  const compact = new Intl.NumberFormat(locale, { notation: 'compact' });
  return (
    <>
      {bounds && (
        <>
          <strong>{t('legend.busy')}</strong>
          <div className="legend-scale">
            {[0, ...bounds.busy].map((bound, level) => (
              <span key={bound}>
                {dot(busyColor(level), 9)}
                {level === 0 ? '0' : `${formatCount(bound, locale)}+`}
              </span>
            ))}
          </div>
          <strong>{t('legend.demand')}</strong>
          <div className="legend-scale">
            {bounds.demand.map((bound, index) => (
              <span key={bound}>
                {dot(
                  MAP_COLORS.airportMajor,
                  2 * (DEMAND_RADIUS_PX[index + 1] ?? DEMAND_RADIUS_PX[1])[0],
                )}
                {`${compact.format(bound)}+`}
              </span>
            ))}
          </div>
        </>
      )}
      <Entry mark={<span className="legend-ring" style={{ borderColor: MAP_COLORS.airport }} />}>
        {t('legend.network')}
      </Entry>
      {hasLinks && (
        <>
          <strong>{t('legend.links')}</strong>
          {SUPPLY_ORDER.map((supply) => (
            <Entry key={supply} mark={line(SUPPLY_COLORS[supply], 3)}>
              {t(`supply.${supply}`)}
            </Entry>
          ))}
          <Entry
            mark={
              <span className="legend-widths">
                {line(SUPPLY_COLORS.unserved, 1)}
                {line(SUPPLY_COLORS.unserved, 3)}
                {line(SUPPLY_COLORS.unserved, 6)}
              </span>
            }
          >
            {t('legend.linkWidth')}
          </Entry>
        </>
      )}
    </>
  );
}
