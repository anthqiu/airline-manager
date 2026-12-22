import { useMemo } from 'react';
import { useAirports, useCatalog, useCompetitors, useRoutes } from '../../hooks/gameQueries';
import { useServicePresetLabel } from '../service/useServicePresetLabel';
import type { CommandLabels } from './describeCommand';

/**
 * Builds the name lookups for {@link describeCommand} from cached queries.
 *
 * @returns Lookups that fall back to `#id` while data is loading.
 */
export function useCommandLabels(): CommandLabels {
  const airports = useAirports();
  const catalog = useCatalog();
  const routes = useRoutes();
  const airlines = useCompetitors();
  const servicePreset = useServicePresetLabel();
  return useMemo(() => {
    const airportCodes = new Map((airports.data ?? []).map((a) => [a.id, a.iataCode]));
    const cityNames = new Map(
      (airports.data ?? []).flatMap((a) =>
        a.city !== null && a.cityName !== null ? [[a.city, a.cityName] as const] : [],
      ),
    );
    const typeCodes = new Map((catalog.data?.aircraftTypes ?? []).map((a) => [a.id, a.typeCode]));
    const routeLabels = new Map((routes.data ?? []).map((r) => [r.id, r.stopCodes.join('–')]));
    const airlineNames = new Map((airlines.data ?? []).map((a) => [a.airline, a.name]));
    const player = (airlines.data ?? []).find((a) => a.isSelf)?.airline;
    return {
      airport: (id) => airportCodes.get(id) ?? `#${id}`,
      aircraftType: (id) => typeCodes.get(id) ?? `#${id}`,
      route: (id) => routeLabels.get(id) ?? `#${id}`,
      airline: (id) => airlineNames.get(id) ?? `#${id}`,
      isPlayer: (id) => id === player,
      servicePreset,
      city: (id) => cityNames.get(id) ?? `#${id}`,
    };
  }, [airports.data, catalog.data, routes.data, airlines.data, servicePreset]);
}
