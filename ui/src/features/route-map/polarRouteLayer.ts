import type { CustomLayerInterface, CustomRenderMethodInput } from 'maplibre-gl';
import type { RouteNetwork } from '../../bindings/RouteNetwork';
import { MAP_COLORS, ROUTE_COLOR_RANGE_KM, ROUTE_OPACITY } from './mapStyle';

/** Floats per vertex: mercator x, y, route ID, then RGB. */
const VERTEX_FLOATS = 6;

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
 * Cost: one `LINES` draw call over a few hundred vertices (only routes that
 * reach above 85.05°), so it does not affect frame rate.
 */
export class PolarRouteLayer implements CustomLayerInterface {
  readonly id = 'polar-routes';
  readonly type = 'custom' as const;
  readonly renderingMode = '2d' as const;

  private readonly vertices: Float32Array;
  private readonly vertexCount: number;
  private hoveredRouteId = -1;
  private buffer: WebGLBuffer | null = null;
  private programs = new Map<string, ProgramInfo>();

  /** @param network - Network whose `polarParts` are drawn. */
  constructor(network: RouteNetwork) {
    const data: number[] = [];
    for (const route of network.routes) {
      const [r, g, b] = routeColor(route.distanceKm);
      for (const part of route.polarParts) {
        for (let i = 1; i < part.length; i += 1) {
          for (const [lon, lat] of [part[i - 1], part[i]]) {
            data.push(mercatorX(lon), mercatorY(lat), route.id, r, g, b);
          }
        }
      }
    }
    this.vertices = new Float32Array(data);
    this.vertexCount = data.length / VERTEX_FLOATS;
  }

  /** Highlights a route like the hovered GeoJSON line; pass `undefined` to clear. */
  setHoveredRoute(routeId: number | undefined): void {
    this.hoveredRouteId = routeId ?? -1;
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
    gl.uniform1f(info.uniforms.opacity, ROUTE_OPACITY.normal);

    const stride = VERTEX_FLOATS * 4;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.buffer);
    gl.enableVertexAttribArray(info.attributes.pos);
    gl.vertexAttribPointer(info.attributes.pos, 2, gl.FLOAT, false, stride, 0);
    gl.enableVertexAttribArray(info.attributes.route);
    gl.vertexAttribPointer(info.attributes.route, 1, gl.FLOAT, false, stride, 8);
    gl.enableVertexAttribArray(info.attributes.color);
    gl.vertexAttribPointer(info.attributes.color, 3, gl.FLOAT, false, stride, 12);

    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.drawArrays(gl.LINES, 0, this.vertexCount);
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
in float a_route;
in vec3 a_color;
uniform float u_hovered_route;
uniform float u_opacity;
out vec4 v_color;
void main() {
  gl_Position = projectTile(a_pos);
  bool hovered = abs(a_route - u_hovered_route) < 0.5;
  float alpha = hovered ? 1.0 : u_opacity;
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
        route: gl.getAttribLocation(program, 'a_route'),
        color: gl.getAttribLocation(program, 'a_color'),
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
        opacity: uniform('u_opacity'),
      },
    };
    this.programs.set(shaderData.variantName, info);
    return info;
  }
}

type ProgramInfo = {
  program: WebGLProgram;
  attributes: { pos: number; route: number; color: number };
  uniforms: Record<
    | 'matrix'
    | 'fallbackMatrix'
    | 'tileMercatorCoords'
    | 'clippingPlane'
    | 'tileOrigin'
    | 'tileOriginPosition'
    | 'transition'
    | 'hoveredRoute'
    | 'opacity',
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

/** Same colour ramp as the `routes` line layer: blue for short routes, orange for long ones. */
function routeColor(distanceKm: number): [number, number, number] {
  const [minKm, maxKm] = ROUTE_COLOR_RANGE_KM;
  const t = Math.min(1, Math.max(0, (distanceKm - minKm) / (maxKm - minKm)));
  const a = hexToRgb(MAP_COLORS.routeShort);
  const b = hexToRgb(MAP_COLORS.routeLong);
  return [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
}

function hexToRgb(hex: string): [number, number, number] {
  const value = Number.parseInt(hex.slice(1), 16);
  return [((value >> 16) & 255) / 255, ((value >> 8) & 255) / 255, (value & 255) / 255];
}
