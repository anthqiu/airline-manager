import { addProtocol, setWorkerUrl } from 'maplibre-gl';
import maplibreWorkerUrl from 'maplibre-gl/dist/maplibre-gl-worker.mjs?url';
import { PMTiles, Protocol, type RangeResponse, type Source } from 'pmtiles';

/** URL of the basemap archive bundled with the front end (see `tools/basemap/`). */
const BASEMAP_URL = '/map/basemap.pmtiles';

/** Key under which the archive is registered; the style refers to `pmtiles://<key>`. */
export const BASEMAP_KEY = 'basemap';

/**
 * A PMTiles source backed by an in-memory copy of the whole archive.
 *
 * @remarks
 * PMTiles normally reads byte ranges over HTTP. Tauri's asset protocol does
 * not support range requests the same way on every platform, and the
 * basemap is small (about 1 MB), so it is loaded once and sliced in memory.
 */
class MemorySource implements Source {
  constructor(
    private readonly key: string,
    private readonly bytes: ArrayBuffer,
  ) {}

  getKey(): string {
    return this.key;
  }

  async getBytes(offset: number, length: number): Promise<RangeResponse> {
    return { data: this.bytes.slice(offset, offset + length) };
  }
}

let registration: Promise<void> | null = null;

/**
 * Prepares MapLibre for offline use: points it at its bundled worker script,
 * loads the bundled basemap and registers the `pmtiles://` protocol.
 *
 * @remarks
 * MapLibre derives its worker URL from its own module URL only on `http(s)`
 * origins. Tauri serves the app from `tauri://localhost` on macOS and Linux,
 * so the worker URL is set explicitly from the asset Vite emits.
 *
 * Safe to call more than once; the work happens only on the first call.
 *
 * @throws If the archive cannot be fetched.
 */
export function registerOfflineBasemap(): Promise<void> {
  registration ??= (async () => {
    setWorkerUrl(maplibreWorkerUrl);
    const response = await fetch(BASEMAP_URL);
    if (!response.ok) {
      throw new Error(`basemap: HTTP ${response.status}`);
    }
    const protocol = new Protocol();
    protocol.add(new PMTiles(new MemorySource(BASEMAP_KEY, await response.arrayBuffer())));
    addProtocol('pmtiles', protocol.tile);
  })();
  return registration;
}
