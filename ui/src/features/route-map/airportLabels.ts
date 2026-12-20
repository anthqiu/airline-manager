import type { Map as MapLibreMap } from 'maplibre-gl';
import type { AirportInfo } from '../../bindings/AirportInfo';
import { MAP_COLORS } from './mapStyle';

/**
 * IATA code labels for airports, with level of detail by airport size.
 *
 * @remarks
 * The offline map style has no glyphs, so labels are drawn on a 2D canvas
 * over the map, redrawn on every map frame. Larger airports appear at lower
 * zoom levels; labels that would overlap a more important one are skipped.
 */

/** Why a label is emphasised; emphasised labels are always tried first. */
export type LabelEmphasis = 'picked' | 'home' | 'network' | 'none';

/** One airport that may get a label. */
export type LabelCandidate = {
  /** Airport ID. */
  id: number;
  /** IATA code shown. */
  code: string;
  /** Longitude, degrees. */
  lon: number;
  /** Latitude, degrees. */
  lat: number;
  /** Lowest zoom at which the label may show. */
  minZoom: number;
  /** Emphasis; changes colour and priority. */
  emphasis: LabelEmphasis;
};

/** A label placed on screen. */
export type PlacedLabel = {
  /** The candidate. */
  candidate: LabelCandidate;
  /** Anchor (the airport) in CSS pixels. */
  x: number;
  /** Anchor in CSS pixels. */
  y: number;
};

/**
 * Zoom thresholds for labels without emphasis: the largest airports by city
 * population get labels first. `rank` counts large airports, biggest city first.
 */
export const LABEL_ZOOM = {
  /** Large airports ranked below this show from {@link LABEL_ZOOM.topZoom}. */
  topRank: 60,
  topZoom: 1,
  /** Large airports ranked below this show from {@link LABEL_ZOOM.majorZoom}. */
  majorRank: 250,
  majorZoom: 2.2,
  /** Other large airports. */
  largeZoom: 3.5,
  /** Medium airports. */
  mediumZoom: 5,
} as const;

/** Label font. */
const FONT = '600 11px system-ui, "Segoe UI", sans-serif';
/** Label box height and gap to the dot, for collisions. Unit: CSS pixels. */
const LABEL_HEIGHT_PX = 13;
const LABEL_OFFSET_PX = 5;
/** Most labels drawn at once. */
const MAX_LABELS = 400;
/** Labels further than this from the view centre on the globe are on the far side. Unit: degrees. */
const GLOBE_VISIBLE_DEG = 80;

const EMPHASIS_ORDER: Record<LabelEmphasis, number> = { picked: 0, home: 1, network: 2, none: 3 };

/**
 * Builds label candidates in priority order.
 *
 * @param airports - Every airport.
 * @param emphasis - Emphasis of particular airports (picked, home, network).
 * @returns Candidates that serve a city, most important first.
 */
export function labelCandidates(
  airports: AirportInfo[],
  emphasis: Map<number, LabelEmphasis>,
): LabelCandidate[] {
  const servedLarge = airports
    .filter((a) => a.city !== null && a.size === 'large')
    .sort(byPopulation);
  const largeRank = new Map(servedLarge.map((a, rank) => [a.id, rank]));
  const candidates = airports
    .filter((a) => a.city !== null || emphasis.has(a.id))
    .map((a): LabelCandidate => {
      const mark = emphasis.get(a.id) ?? 'none';
      const rank = largeRank.get(a.id);
      let minZoom: number;
      if (mark !== 'none') {
        minZoom = 0;
      } else if (rank === undefined) {
        minZoom = LABEL_ZOOM.mediumZoom;
      } else if (rank < LABEL_ZOOM.topRank) {
        minZoom = LABEL_ZOOM.topZoom;
      } else if (rank < LABEL_ZOOM.majorRank) {
        minZoom = LABEL_ZOOM.majorZoom;
      } else {
        minZoom = LABEL_ZOOM.largeZoom;
      }
      return { id: a.id, code: a.iataCode, lon: a.lonDeg, lat: a.latDeg, minZoom, emphasis: mark };
    });
  const population = new Map(airports.map((a) => [a.id, a.cityPopulationThousands ?? 0]));
  return candidates.sort(
    (a, b) =>
      EMPHASIS_ORDER[a.emphasis] - EMPHASIS_ORDER[b.emphasis] ||
      a.minZoom - b.minZoom ||
      (population.get(b.id) ?? 0) - (population.get(a.id) ?? 0) ||
      a.id - b.id,
  );
}

/** Larger city first, then airport ID. */
function byPopulation(a: AirportInfo, b: AirportInfo): number {
  return (b.cityPopulationThousands ?? 0) - (a.cityPopulationThousands ?? 0) || a.id - b.id;
}

/**
 * Chooses which labels to draw: in priority order, those allowed at this
 * zoom, on screen, and not overlapping a label already placed.
 *
 * @param candidates - Candidates from {@link labelCandidates}.
 * @param zoom - Current map zoom.
 * @param project - Screen position of a point, or `null` if it is hidden.
 * @param size - Viewport size in CSS pixels.
 * @param measure - Text width in CSS pixels.
 */
export function placeLabels(
  candidates: LabelCandidate[],
  zoom: number,
  project: (lon: number, lat: number) => { x: number; y: number } | null,
  size: { width: number; height: number },
  measure: (text: string) => number,
): PlacedLabel[] {
  const placed: PlacedLabel[] = [];
  const boxes: [number, number, number, number][] = [];
  for (const candidate of candidates) {
    if (placed.length >= MAX_LABELS) {
      break;
    }
    if (candidate.minZoom > zoom) {
      continue;
    }
    const point = project(candidate.lon, candidate.lat);
    if (!point || point.x < 0 || point.y < 0 || point.x > size.width || point.y > size.height) {
      continue;
    }
    const width = measure(candidate.code);
    const box: [number, number, number, number] = [
      point.x - width / 2,
      point.y - LABEL_OFFSET_PX - LABEL_HEIGHT_PX,
      point.x + width / 2,
      point.y - LABEL_OFFSET_PX,
    ];
    if (boxes.some((b) => box[0] < b[2] && box[2] > b[0] && box[1] < b[3] && box[3] > b[1])) {
      continue;
    }
    boxes.push(box);
    placed.push({ candidate, x: point.x, y: point.y });
  }
  return placed;
}

/** Colour of a label by emphasis. */
const LABEL_COLORS: Record<LabelEmphasis, string> = {
  picked: MAP_COLORS.picked,
  home: MAP_COLORS.homeBase,
  network: '#ffffff',
  none: '#b7c6d4',
};

/** Draws labels on a canvas that follows the map. */
export class AirportLabelOverlay {
  private readonly canvas: HTMLCanvasElement;
  private readonly context: CanvasRenderingContext2D | null;
  private candidates: LabelCandidate[] = [];
  private readonly widths = new Map<string, number>();
  private readonly handleRender = () => this.draw();

  /** @param map - The map to label; the canvas is added to its container. */
  constructor(private readonly map: MapLibreMap) {
    this.canvas = document.createElement('canvas');
    this.canvas.className = 'airport-labels';
    map.getContainer().appendChild(this.canvas);
    this.context = this.canvas.getContext('2d');
    map.on('render', this.handleRender);
  }

  /** Replaces the candidates and redraws. */
  setCandidates(candidates: LabelCandidate[]): void {
    this.candidates = candidates;
    this.draw();
  }

  /** Removes the canvas and stops listening to the map. */
  remove(): void {
    this.map.off('render', this.handleRender);
    this.canvas.remove();
  }

  private draw(): void {
    const context = this.context;
    if (!context) {
      return;
    }
    const container = this.map.getContainer();
    const width = container.clientWidth;
    const height = container.clientHeight;
    const ratio = window.devicePixelRatio || 1;
    if (this.canvas.width !== Math.round(width * ratio)) {
      this.canvas.width = Math.round(width * ratio);
    }
    if (this.canvas.height !== Math.round(height * ratio)) {
      this.canvas.height = Math.round(height * ratio);
    }
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, width, height);
    context.font = FONT;
    context.textAlign = 'center';
    context.textBaseline = 'bottom';
    context.lineJoin = 'round';

    const isGlobe = this.map.getProjection()?.type === 'globe';
    const center = this.map.getCenter();
    const project = (lon: number, lat: number) => {
      if (isGlobe && angularDistanceDeg(center.lng, center.lat, lon, lat) > GLOBE_VISIBLE_DEG) {
        return null;
      }
      return this.map.project([lon, lat]);
    };
    const measure = (text: string) => {
      let w = this.widths.get(text);
      if (w === undefined) {
        w = context.measureText(text).width + 4;
        this.widths.set(text, w);
      }
      return w;
    };
    for (const { candidate, x, y } of placeLabels(
      this.candidates,
      this.map.getZoom(),
      project,
      { width, height },
      measure,
    )) {
      context.lineWidth = 3;
      context.strokeStyle = 'rgba(11, 22, 34, 0.9)';
      context.strokeText(candidate.code, x, y - LABEL_OFFSET_PX);
      context.fillStyle = LABEL_COLORS[candidate.emphasis];
      context.fillText(candidate.code, x, y - LABEL_OFFSET_PX);
    }
  }
}

/** Great-circle angle between two points. Unit: degrees. */
function angularDistanceDeg(lon1: number, lat1: number, lon2: number, lat2: number): number {
  const rad = Math.PI / 180;
  const cos =
    Math.sin(lat1 * rad) * Math.sin(lat2 * rad) +
    Math.cos(lat1 * rad) * Math.cos(lat2 * rad) * Math.cos((lon2 - lon1) * rad);
  return Math.acos(Math.min(1, Math.max(-1, cos))) / rad;
}
