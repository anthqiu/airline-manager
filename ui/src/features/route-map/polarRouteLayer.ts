import type {
  CustomLayerInterface,
  CustomRenderMethodInput,
  Map as MapLibreMap,
} from 'maplibre-gl';
import type { RouteArc } from '../../bindings/RouteArc';
import { ROUTE_OPACITY } from './mapStyle';
import { ROUTE_HOVER_EXTRA_PX } from './routeStyle';

/** Floats per vertex: this end (mercator x, y), other end (x, y), side, route ID, RGB, width. */
const VERTEX_FLOATS = 11;

/** Offset of the opacity float in a vertex, and of the route ID. */
const ALPHA_OFFSET = 10;
const ROUTE_OFFSET = 5;

/** Colour (0..1 RGB) and width (CSS pixels) of one route. */
export type PolarRouteStyle = { rgb: [number, number, number]; widthPx: number };

/** Corners of the two triangles of a segment quad: [use far end?, side]. */
const QUAD_CORNERS: ReadonlyArray<[boolean, number]> = [
  [false, -1],
  [false, 1],
  [true, 1],
  [false, -1],
  [true, 1],
  [true, -1],
];

/** Distance from the cursor, in CSS pixels, within which a polar segment counts as hovered. */
const PICK_RADIUS_PX = 5;

/** Lines the layer can draw: an ID and the parts over a polar cap. */
export type PolarLine = Pick<RouteArc, 'id' | 'polarParts'>;

/** Route data needed for hover picking. */
type PolarRoute = {
  id: number;
  /** Polar parts as `[lon, lat]` points. */
  parts: [number, number][][];
};

/**
 * Draws the parts of routes that cross a polar cap in the globe view.
 *
 * @remarks
 * MapLibre tiles everything in Web Mercator, which stops at ±85.05° latitude,
 * so GeoJSON lines are clamped there and a route over the pole turns into a
 * ring around the cap. The core cuts such routes at the cap edge
 * (`RouteArc.polarParts`); this WebGL layer draws the cut-off parts with
 * MapLibre's own globe projection, which maps any mercator `y` (also beyond
 * the tile range) onto the sphere. It only draws in the globe view: the flat
 * map cannot show the caps.
 *
 * Lines are drawn as screen-space quads so their width matches the
 * `routes` line layer (WebGL `LINES` are always one device pixel wide).
 * MapLibre's `queryRenderedFeatures` cannot see custom layers, so
 * {@link PolarRouteLayer.pick} does the hover hit test.
 *
 * Cost: one draw call over a few thousand vertices (only routes that reach
 * above 85.05°), and a hit test over a few hundred points per mouse move, so
 * it does not affect frame rate.
 */
export class PolarRouteLayer implements CustomLayerInterface {
  readonly id = 'polar-routes';
  readonly type = 'custom' as const;
  readonly renderingMode = '2d' as const;

  private readonly vertices: Float32Array;
  private readonly vertexCount: number;
  private readonly routes: PolarRoute[] = [];
  private hoveredRouteId = -1;
  private isDirty = false;
  private buffer: WebGLBuffer | null = null;
  private programs = new Map<string, ProgramInfo>();

  /**
   * @param lines - Routes (or links between airports) whose `polarParts` are drawn.
   * @param styleOf - Colour and width of each route, as in the line layer.
   */
  constructor(lines: PolarLine[], styleOf: (routeId: number) => PolarRouteStyle) {
    const data: number[] = [];
    for (const route of lines) {
      if (route.polarParts.length === 0) {
        continue;
      }
      this.routes.push({ id: route.id, parts: route.polarParts });
      const {
        rgb: [r, g, b],
        widthPx,
      } = styleOf(route.id);
      for (const part of route.polarParts) {
        for (let i = 1; i < part.length; i += 1) {
          const a = [mercatorX(part[i - 1][0]), mercatorY(part[i - 1][1])];
          const z = [mercatorX(part[i][0]), mercatorY(part[i][1])];
          for (const [isFar, side] of QUAD_CORNERS) {
            const [self, other] = isFar ? [z, a] : [a, z];
            // `side` is flipped at the far end so both ends offset to the same side.
            data.push(
              self[0],
              self[1],
              other[0],
              other[1],
              isFar ? -side : side,
              route.id,
              r,
              g,
              b,
              widthPx,
              ROUTE_OPACITY.normal,
            );
          }
        }
      }
    }
    this.vertices = new Float32Array(data);
    this.vertexCount = data.length / VERTEX_FLOATS;
  }

  /**
   * Finds the polar route segment under a screen point.
   *
   * @param map - The map the layer is on; must be in the globe view.
   * @param point - Cursor position in CSS pixels relative to the map canvas.
   * @returns The ID of the nearest route within a few pixels, or `undefined`.
   */
  pick(map: MapLibreMap, point: { x: number; y: number }): number | undefined {
    if (this.routes.length === 0 || map.getProjection().type !== 'globe') {
      return undefined;
    }
    const center = map.getCenter();
    const view = unitVector(center.lng, center.lat);
    let best: { id: number; distance: number } | undefined;
    for (const route of this.routes) {
      for (const part of route.parts) {
        let prev: { x: number; y: number } | null = null;
        for (const [lon, lat] of part) {
          // Skip points on the far side of the globe.
          const v = unitVector(lon, lat);
          const isVisible = v[0] * view[0] + v[1] * view[1] + v[2] * view[2] > 0.15;
          const screen = isVisible ? map.project([lon, lat]) : null;
          if (prev && screen) {
            const distance = distanceToSegment(point, prev, screen);
            if (distance <= PICK_RADIUS_PX && (!best || distance < best.distance)) {
              best = { id: route.id, distance };
            }
          }
          prev = screen;
        }
      }
    }
    return best?.id;
  }

  /** Highlights a route like the hovered GeoJSON line; pass `undefined` to clear. */
  setHoveredRoute(routeId: number | undefined): void {
    this.hoveredRouteId = routeId ?? -1;
  }

  /**
   * Dims every route not in `kept`; pass `null` to draw all routes normally.
   * The caller repaints the map afterwards.
   *
   * @param kept - IDs of the routes that stay at normal opacity.
   */
  setKeptRoutes(kept: ReadonlySet<number> | null): void {
    for (let v = 0; v < this.vertexCount; v += 1) {
      const base = v * VERTEX_FLOATS;
      const isKept = kept === null || kept.has(this.vertices[base + ROUTE_OFFSET]);
      this.vertices[base + ALPHA_OFFSET] = isKept ? ROUTE_OPACITY.normal : ROUTE_OPACITY.dimmed;
    }
    this.isDirty = true;
  }

  onAdd(_map: unknown, gl: WebGLRenderingContext | WebGL2RenderingContext): void {
    this.buffer = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.vertices, gl.STATIC_DRAW);
  }

  onRemove(_map: unknown, gl: WebGLRenderingContext | WebGL2RenderingContext): void {
    gl.deleteBuffer(this.buffer);
    for (const info of this.programs.values()) {
      gl.deleteProgram(info.program);
    }
    this.programs.clear();
  }

  render(gl: WebGLRenderingContext | WebGL2RenderingContext, args: CustomRenderMethodInput): void {
    if (this.vertexCount === 0 || args.shaderData.variantName !== 'globe' || !this.buffer) {
      return;
    }
    const info = this.programFor(gl, args.shaderData);
    if (!info) {
      return;
    }
    if (this.isDirty) {
      gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
      gl.bufferData(gl.ARRAY_BUFFER, this.vertices, gl.STATIC_DRAW);
      this.isDirty = false;
    }
    const projection = args.defaultProjectionData;
    gl.useProgram(info.program);
    gl.uniformMatrix4fv(info.uniforms.matrix, false, projection.mainMatrix);
    gl.uniformMatrix4fv(info.uniforms.fallbackMatrix, false, projection.fallbackMatrix);
    gl.uniform4fv(info.uniforms.tileMercatorCoords, projection.tileMercatorCoords);
    gl.uniform4fv(info.uniforms.clippingPlane, projection.clippingPlane);
    gl.uniform4fv(info.uniforms.tileOrigin, projection.tileOrigin);
    gl.uniform2fv(info.uniforms.tileOriginPosition, projection.tileOriginPosition);
    gl.uniform1f(info.uniforms.transition, projection.projectionTransition);
    gl.uniform1f(info.uniforms.hoveredRoute, this.hoveredRouteId);
    gl.uniform1f(info.uniforms.hoveredOpacity, ROUTE_OPACITY.hovered);
    // Widths are in CSS pixels in the style; the shader works in device pixels.
    gl.uniform1f(info.uniforms.pixelRatio, window.devicePixelRatio || 1);
    gl.uniform1f(info.uniforms.hoveredExtra, ROUTE_HOVER_EXTRA_PX);
    gl.uniform2f(info.uniforms.viewport, gl.drawingBufferWidth, gl.drawingBufferHeight);

    const stride = VERTEX_FLOATS * 4;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    const attribute = (location: number, size: number, offsetFloats: number) => {
      gl.enableVertexAttribArray(location);
      gl.vertexAttribPointer(location, size, gl.FLOAT, false, stride, offsetFloats * 4);
    };
    attribute(info.attributes.pos, 2, 0);
    attribute(info.attributes.other, 2, 2);
    attribute(info.attributes.side, 1, 4);
    attribute(info.attributes.route, 1, 5);
    attribute(info.attributes.color, 3, 6);
    attribute(info.attributes.width, 1, 9);
    attribute(info.attributes.alpha, 1, ALPHA_OFFSET);

    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.drawArrays(gl.TRIANGLES, 0, this.vertexCount);
  }

  /** Compiles (once per projection variant) the shader that uses MapLibre's projection prelude. */
  private programFor(
    gl: WebGLRenderingContext | WebGL2RenderingContext,
    shaderData: CustomRenderMethodInput['shaderData'],
  ): ProgramInfo | null {
    const cached = this.programs.get(shaderData.variantName);
    if (cached) {
      return cached;
    }
    const vertexSource = `#version 300 es
${shaderData.vertexShaderPrelude}
${shaderData.define}
in vec2 a_pos;
in vec2 a_other;
in float a_side;
in float a_route;
in vec3 a_color;
in float a_width;
in float a_alpha;
uniform float u_hovered_route;
uniform float u_hovered_opacity;
uniform float u_pixel_ratio;
uniform float u_hovered_extra;
uniform vec2 u_viewport;
out vec4 v_color;
void main() {
  vec4 self = projectTile(a_pos);
  vec4 other = projectTile(a_other);
  bool hovered = abs(a_route - u_hovered_route) < 0.5;
  // Offset perpendicular to the segment in screen space, by half the line width.
  vec2 selfPx = self.xy / self.w * u_viewport * 0.5;
  vec2 otherPx = other.xy / other.w * u_viewport * 0.5;
  vec2 dir = otherPx - selfPx;
  dir = length(dir) > 1e-6 ? normalize(dir) : vec2(1.0, 0.0);
  vec2 normal = vec2(-dir.y, dir.x);
  float halfWidth = 0.5 * (a_width + (hovered ? u_hovered_extra : 0.0)) * u_pixel_ratio;
  self.xy += normal * a_side * halfWidth * 2.0 / u_viewport * self.w;
  gl_Position = self;
  float alpha = hovered ? u_hovered_opacity : a_alpha;
  vec3 rgb = hovered ? vec3(1.0) : a_color;
  v_color = vec4(rgb * alpha, alpha);
}`;
    const fragmentSource = `#version 300 es
precision mediump float;
in vec4 v_color;
out vec4 fragColor;
void main() {
  fragColor = v_color;
}`;
    const program = linkProgram(gl, vertexSource, fragmentSource);
    if (!program) {
      return null;
    }
    const uniform = (name: string) => gl.getUniformLocation(program, name);
    const info: ProgramInfo = {
      program,
      attributes: {
        pos: gl.getAttribLocation(program, 'a_pos'),
        other: gl.getAttribLocation(program, 'a_other'),
        side: gl.getAttribLocation(program, 'a_side'),
        route: gl.getAttribLocation(program, 'a_route'),
        color: gl.getAttribLocation(program, 'a_color'),
        width: gl.getAttribLocation(program, 'a_width'),
        alpha: gl.getAttribLocation(program, 'a_alpha'),
      },
      uniforms: {
        matrix: uniform('u_projection_matrix'),
        fallbackMatrix: uniform('u_projection_fallback_matrix'),
        tileMercatorCoords: uniform('u_projection_tile_mercator_coords'),
        clippingPlane: uniform('u_projection_clipping_plane'),
        tileOrigin: uniform('u_projection_tile_origin'),
        tileOriginPosition: uniform('u_projection_tile_origin_position'),
        transition: uniform('u_projection_transition'),
        hoveredRoute: uniform('u_hovered_route'),
        hoveredOpacity: uniform('u_hovered_opacity'),
        pixelRatio: uniform('u_pixel_ratio'),
        hoveredExtra: uniform('u_hovered_extra'),
        viewport: uniform('u_viewport'),
      },
    };
    this.programs.set(shaderData.variantName, info);
    return info;
  }
}

type ProgramInfo = {
  program: WebGLProgram;
  attributes: {
    pos: number;
    other: number;
    side: number;
    route: number;
    color: number;
    width: number;
    alpha: number;
  };
  uniforms: Record<
    | 'matrix'
    | 'fallbackMatrix'
    | 'tileMercatorCoords'
    | 'clippingPlane'
    | 'tileOrigin'
    | 'tileOriginPosition'
    | 'transition'
    | 'hoveredRoute'
    | 'hoveredOpacity'
    | 'pixelRatio'
    | 'hoveredExtra'
    | 'viewport',
    WebGLUniformLocation | null
  >;
};

function linkProgram(
  gl: WebGLRenderingContext | WebGL2RenderingContext,
  vertexSource: string,
  fragmentSource: string,
): WebGLProgram | null {
  const compile = (type: number, source: string) => {
    const shader = gl.createShader(type);
    if (!shader) {
      return null;
    }
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      console.error('polar route shader:', gl.getShaderInfoLog(shader));
      return null;
    }
    return shader;
  };
  const vertexShader = compile(gl.VERTEX_SHADER, vertexSource);
  const fragmentShader = compile(gl.FRAGMENT_SHADER, fragmentSource);
  const program = gl.createProgram();
  if (!vertexShader || !fragmentShader || !program) {
    return null;
  }
  gl.attachShader(program, vertexShader);
  gl.attachShader(program, fragmentShader);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    console.error('polar route program:', gl.getProgramInfoLog(program));
    return null;
  }
  return program;
}

/** Web Mercator x in MapLibre's world units (0..1 for -180..180°; unwrapped longitudes go beyond). */
function mercatorX(lonDeg: number): number {
  return (lonDeg + 180) / 360;
}

/** Web Mercator y in MapLibre's world units (0 at 85.05° N, 1 at 85.05° S; beyond near the poles). */
function mercatorY(latDeg: number): number {
  const lat = (latDeg * Math.PI) / 180;
  return 0.5 - Math.log(Math.tan(Math.PI / 4 + lat / 2)) / (2 * Math.PI);
}

/** Unit vector of a point on the sphere, for visibility tests. */
function unitVector(lonDeg: number, latDeg: number): [number, number, number] {
  const lon = (lonDeg * Math.PI) / 180;
  const lat = (latDeg * Math.PI) / 180;
  return [Math.cos(lat) * Math.cos(lon), Math.cos(lat) * Math.sin(lon), Math.sin(lat)];
}

/** Distance in pixels from point `p` to segment `a`-`b`. */
function distanceToSegment(
  p: { x: number; y: number },
  a: { x: number; y: number },
  b: { x: number; y: number },
): number {
  const dx = b.x - a.x;
  const dy = b.y - a.y;
  const lengthSq = dx * dx + dy * dy;
  const t =
    lengthSq > 0 ? Math.min(1, Math.max(0, ((p.x - a.x) * dx + (p.y - a.y) * dy) / lengthSq)) : 0;
  return Math.hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
}

/** Converts `#rrggbb` to 0..1 RGB for the shader. */
export function hexToRgb(hex: string): [number, number, number] {
  const value = Number.parseInt(hex.slice(1), 16);
  return [((value >> 16) & 255) / 255, ((value >> 8) & 255) / 255, (value & 255) / 255];
}
