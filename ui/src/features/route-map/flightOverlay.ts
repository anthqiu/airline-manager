import type { Map as MapLibreMap } from 'maplibre-gl';
import type { AirlineId } from '../../bindings/AirlineId';
import type { FlightSchedule } from '../../bindings/FlightSchedule';
import type { ScheduledFlight } from '../../bindings/ScheduledFlight';
import { useFlightClock } from '../../stores/flightClockStore';
import { airborneFraction, flightKey, flightPoints, pointAlong } from './flightPosition';
import { type Projector, type ScreenPoint, projectorOf } from './globeProjector';
import { FLIGHT_COLORS } from './trafficStyle';

/** An aircraft seen from above, nose up, centred on the origin. About 22 units long. */
const AIRCRAFT_SHAPE =
  'M0,-11 C1.2,-11 1.8,-8.5 1.8,-6.5 L1.8,-3 L11,3 L11,5.2 L1.8,2.4 L1.3,7.2 L4,9.4 L4,11 ' +
  'L0,9.9 L-4,11 L-4,9.4 L-1.3,7.2 L-1.8,2.4 L-11,5.2 L-11,3 L-1.8,-3 L-1.8,-6.5 ' +
  'C-1.8,-8.5 -1.2,-11 0,-11 Z';

/** Aircraft scale at zoom 6 (near) and zoom 1 (far), linear in between. */
const SCALE = { near: 1.15, far: 0.6 } as const;
/** Extra scale of the selected aircraft. */
const SELECTED_SCALE = 1.4;
/** How far from an aircraft a click or hover still hits it. Unit: CSS pixels. */
const HIT_RADIUS_PX = 12;
/** Step along the path that gives the nose direction. */
const HEADING_STEP = 0.004;
/** Width of the selected flight's track. Unit: CSS pixels. */
const TRACK_WIDTH_PX = 2.5;

/**
 * Draws the aircraft in the air at the time of {@link useFlightClock}, and
 * the track of the selected flight: solid where flown, dashed ahead.
 *
 * @remarks
 * A 2D canvas over the map, like the airport labels. It redraws when the
 * clock or the map moves, without repainting the map itself, and can show
 * aircraft over the poles, where the map's own layers end.
 */
export class FlightOverlay {
  private readonly canvas: HTMLCanvasElement;
  private readonly context: CanvasRenderingContext2D | null;
  private readonly shape = new Path2D(AIRCRAFT_SHAPE);
  private readonly unsubscribe: () => void;
  private schedule: FlightSchedule | null = null;
  private player: AirlineId | null = null;
  private selected: string | null = null;
  private drawn: { flight: ScheduledFlight; x: number; y: number }[] = [];
  private readonly handleRender = () => this.draw();

  /** @param map - The map to draw over; the canvas is added to its container. */
  constructor(private readonly map: MapLibreMap) {
    this.canvas = document.createElement('canvas');
    this.canvas.className = 'airport-labels';
    map.getContainer().appendChild(this.canvas);
    this.context = this.canvas.getContext('2d');
    map.on('render', this.handleRender);
    this.unsubscribe = useFlightClock.subscribe((state, previous) => {
      if (state.minute !== previous.minute) {
        this.draw();
      }
    });
  }

  /**
   * Replaces the flights and redraws.
   *
   * @param schedule - The week's flights, or `null` to draw none.
   * @param player - The player's airline, drawn in its own colour.
   */
  setSchedule(schedule: FlightSchedule | null, player: AirlineId): void {
    this.schedule = schedule;
    this.player = player;
    this.draw();
  }

  /** Selects a flight by its {@link flightKey}, or none, and redraws. */
  setSelected(key: string | null): void {
    this.selected = key;
    this.draw();
  }

  /** Finds the aircraft nearest to a screen point, if one is close enough. */
  pick(point: ScreenPoint): ScheduledFlight | undefined {
    let best: ScheduledFlight | undefined;
    let nearest: number = HIT_RADIUS_PX;
    for (const { flight, x, y } of this.drawn) {
      const distance = Math.hypot(x - point.x, y - point.y);
      if (distance <= nearest) {
        nearest = distance;
        best = flight;
      }
    }
    return best;
  }

  /** Removes the canvas and stops listening to the map and the clock. */
  remove(): void {
    this.unsubscribe();
    this.map.off('render', this.handleRender);
    this.canvas.remove();
  }

  private draw(): void {
    const { context, map, schedule } = this;
    this.drawn = [];
    if (!context) {
      return;
    }
    const container = map.getContainer();
    const ratio = window.devicePixelRatio || 1;
    const width = Math.round(container.clientWidth * ratio);
    const height = Math.round(container.clientHeight * ratio);
    if (this.canvas.width !== width || this.canvas.height !== height) {
      this.canvas.width = width;
      this.canvas.height = height;
    }
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    context.clearRect(0, 0, container.clientWidth, container.clientHeight);
    if (!schedule) {
      return;
    }
    const minute = useFlightClock.getState().minute;
    const project = projectorOf(map);
    const zoomed = Math.min(1, Math.max(0, (map.getZoom() - 1) / 5));
    const scale = SCALE.far + (SCALE.near - SCALE.far) * zoomed;

    let selected: { flight: ScheduledFlight; fraction: number | null } | null = null;
    for (const flight of schedule.flights) {
      const fraction = airborneFraction(flight, minute);
      if (this.selected !== null && flightKey(flight) === this.selected) {
        selected = { flight, fraction };
      } else if (fraction !== null) {
        const color = flight.airline === this.player ? FLIGHT_COLORS.own : FLIGHT_COLORS.rival;
        this.drawAircraft(context, project, flight, fraction, color, scale);
      }
    }
    // The selected flight is drawn last, on top.
    if (selected) {
      const { flight, fraction } = selected;
      this.drawTrack(context, project, flight, fraction ?? 0);
      if (fraction !== null) {
        const size = scale * SELECTED_SCALE;
        this.drawAircraft(context, project, flight, fraction, FLIGHT_COLORS.selected, size);
      }
    }
  }

  private drawAircraft(
    context: CanvasRenderingContext2D,
    project: Projector,
    flight: ScheduledFlight,
    fraction: number,
    color: string,
    scale: number,
  ): void {
    const { points } = (this.schedule as FlightSchedule).paths[flight.path];
    const along = (f: number) => pointAlong(points, flight.isReversed ? 1 - f : f);
    const at = project(along(fraction));
    if (!at) {
      return;
    }
    // Point the nose along the path as seen on screen.
    const isLate = fraction > 0.5;
    const near = this.map.project(along(fraction + (isLate ? -HEADING_STEP : HEADING_STEP)));
    const [dx, dy] = isLate ? [at.x - near.x, at.y - near.y] : [near.x - at.x, near.y - at.y];
    context.save();
    context.translate(at.x, at.y);
    context.rotate(Math.atan2(dx, -dy));
    context.scale(scale, scale);
    context.lineJoin = 'round';
    context.lineWidth = 2;
    context.strokeStyle = 'rgba(11, 22, 34, 0.9)';
    context.stroke(this.shape);
    context.fillStyle = color;
    context.fill(this.shape);
    context.restore();
    this.drawn.push({ flight, x: at.x, y: at.y });
  }

  private drawTrack(
    context: CanvasRenderingContext2D,
    project: Projector,
    flight: ScheduledFlight,
    fraction: number,
  ): void {
    const points = flightPoints(flight, (this.schedule as FlightSchedule).paths);
    const here = pointAlong(points, fraction);
    const passed = Math.floor(fraction * (points.length - 1)) + 1;
    context.save();
    context.lineWidth = TRACK_WIDTH_PX;
    context.lineCap = 'round';
    context.lineJoin = 'round';
    context.strokeStyle = FLIGHT_COLORS.selected;
    if (fraction > 0) {
      strokeVisible(context, project, [...points.slice(0, passed), here]);
    }
    context.globalAlpha = 0.7;
    context.setLineDash([2, 7]);
    strokeVisible(context, project, [here, ...points.slice(passed)]);
    context.restore();
  }
}

/** Strokes a line, leaving out its points on the far side of the globe. */
function strokeVisible(
  context: CanvasRenderingContext2D,
  project: Projector,
  points: [number, number][],
): void {
  context.beginPath();
  let isDown = false;
  for (const point of points) {
    const at = project(point);
    if (at && isDown) {
      context.lineTo(at.x, at.y);
    } else if (at) {
      context.moveTo(at.x, at.y);
    }
    isDown = at !== null;
  }
  context.stroke();
}
