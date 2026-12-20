import { useMemo } from 'react';
import { useAirports, useCatalog, useRoutes } from '../../hooks/gameQueries';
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
  return useMemo(() => {
    const airportCodes = new Map((airports.data ?? []).map((a) => [a.id, a.iataCode]));
    const typeCodes = new Map((catalog.data?.aircraftTypes ?? []).map((a) => [a.id, a.typeCode]));
    const routeLabels = new Map(
      (routes.data ?? []).map((r) => [r.id, `${r.originCode}–${r.destinationCode}`]),
    );
    return {
      airport: (id) => airportCodes.get(id) ?? `#${id}`,
      aircraftType: (id) => typeCodes.get(id) ?? `#${id}`,
      route: (id) => routeLabels.get(id) ?? `#${id}`,
    };
  }, [airports.data, catalog.data, routes.data]);
}
