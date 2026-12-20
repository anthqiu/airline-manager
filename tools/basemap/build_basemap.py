"""Builds the offline vector basemap (PMTiles) from Natural Earth GeoJSON.

The output is a single PMTiles archive of Mapbox Vector Tiles (zoom 0-5)
with three layers:

* ``land``       - land polygons (``ne_110m_land`` for z0-1, ``ne_50m_land`` above)
* ``lakes``      - large lakes (``ne_50m_lakes``), drawn over land
* ``boundaries`` - land boundaries between countries
  (``ne_50m_admin_0_boundary_lines_land``)

Natural Earth is in the public domain. See README.md for the data source.

Usage::

    python build_basemap.py --src <dir with Natural Earth GeoJSON> --out basemap.pmtiles

The script is deterministic: the same input files give a byte-identical archive.
"""

from __future__ import annotations

import argparse
import gzip
import json
import math
from pathlib import Path

import mapbox_vector_tile
import numpy as np
import shapely
from pmtiles.tile import Compression, TileType, zxy_to_tileid
from pmtiles.writer import Writer
from shapely.geometry import box, shape
from shapely.strtree import STRtree

# Web Mercator constants (EPSG:3857).
EARTH_RADIUS_M = 6378137.0
MAX_LAT_DEG = 85.0511287798066
WORLD_HALF_M = math.pi * EARTH_RADIUS_M

MIN_ZOOM = 0
MAX_ZOOM = 6
TILE_EXTENT = 4096
# Extra margin around each tile, in tile pixels (of 256), so strokes do not show seams.
BUFFER_PX = 4


def to_mercator(coords: np.ndarray) -> np.ndarray:
    """Projects an (N, 2) array of lon/lat degrees to Web Mercator metres."""
    lon = np.radians(coords[:, 0])
    lat = np.radians(np.clip(coords[:, 1], -MAX_LAT_DEG, MAX_LAT_DEG))
    x = EARTH_RADIUS_M * lon
    y = EARTH_RADIUS_M * np.log(np.tan(math.pi / 4.0 + lat / 2.0))
    return np.column_stack([x, y])


def load_layer(path: Path) -> list:
    """Loads a GeoJSON file and returns its geometries in Web Mercator."""
    with path.open(encoding="utf-8") as f:
        data = json.load(f)
    geoms = []
    for feature in data["features"]:
        geom = shape(feature["geometry"])
        if geom.is_empty:
            continue
        geom = shapely.transform(geom, to_mercator)
        if not geom.is_valid:
            geom = shapely.make_valid(geom)
        geoms.append(geom)
    return geoms


def tile_bounds(z: int, x: int, y: int) -> tuple[float, float, float, float]:
    """Returns the Web Mercator bounds (minx, miny, maxx, maxy) of a tile."""
    size = 2.0 * WORLD_HALF_M / (1 << z)
    minx = -WORLD_HALF_M + x * size
    maxy = WORLD_HALF_M - y * size
    return (minx, maxy - size, minx + size, maxy)


class Layer:
    """One source layer with a spatial index and per-zoom simplified copies."""

    def __init__(self, name: str, dim: int, geoms_by_zoom: dict[int, list]):
        self.name = name
        self.dim = dim
        self.geoms_by_zoom = geoms_by_zoom
        self.trees = {z: STRtree(g) for z, g in geoms_by_zoom.items()}

    def features(self, z: int, clip_box) -> list[dict]:
        geoms = self.geoms_by_zoom[z]
        out = []
        for idx in sorted(self.trees[z].query(clip_box)):
            clipped = keep_dimension(shapely.clip_by_rect(geoms[idx], *clip_box.bounds), self.dim)
            if clipped is None:
                continue
            out.append({"geometry": clipped.wkt, "properties": {}})
        return out


def keep_dimension(geom, dim: int):
    """Keeps only the parts of `geom` with dimension `dim` (1 = lines, 2 = polygons).

    Clipping can turn a polygon into a collection that also holds slivers
    (points or lines), which vector tiles cannot encode in one feature.
    """
    if geom.is_empty:
        return None
    parts = shapely.get_parts(geom) if geom.geom_type == "GeometryCollection" else [geom]
    parts = [p for p in parts if not p.is_empty and shapely.get_dimensions(p) == dim]
    if not parts:
        return None
    if len(parts) == 1:
        return parts[0]
    return shapely.union_all(parts) if dim == 2 else shapely.line_merge(shapely.union_all(parts))


def simplified(geoms: list, z: int) -> list:
    """Simplifies geometries to about half a screen pixel at zoom `z`."""
    metres_per_px = 2.0 * WORLD_HALF_M / (256 * (1 << z))
    result = []
    for g in geoms:
        s = g.simplify(metres_per_px * 0.5, preserve_topology=True)
        if not s.is_empty:
            result.append(s)
    return result


def build(src: Path, out: Path) -> None:
    land_lo = load_layer(src / "ne_110m_land.geojson")
    land_hi = load_layer(src / "ne_50m_land.geojson")
    lakes = load_layer(src / "ne_50m_lakes.geojson")
    borders = load_layer(src / "ne_50m_admin_0_boundary_lines_land.geojson")

    zooms = range(MIN_ZOOM, MAX_ZOOM + 1)
    layers = [
        Layer("land", 2, {z: simplified(land_lo if z < 2 else land_hi, z) for z in zooms}),
        Layer("lakes", 2, {z: simplified(lakes, z) for z in zooms}),
        Layer("boundaries", 1, {z: simplified(borders, z) for z in zooms}),
    ]

    tiles: list[tuple[int, bytes]] = []
    for z in zooms:
        n = 1 << z
        buffer_m = BUFFER_PX * 2.0 * WORLD_HALF_M / (256 * n)
        for x in range(n):
            for y in range(n):
                minx, miny, maxx, maxy = tile_bounds(z, x, y)
                clip_box = box(minx - buffer_m, miny - buffer_m, maxx + buffer_m, maxy + buffer_m)
                payload = []
                for layer in layers:
                    feats = layer.features(z, clip_box)
                    if feats:
                        payload.append({"name": layer.name, "features": feats})
                if not payload:
                    continue
                mvt = mapbox_vector_tile.encode(
                    payload,
                    default_options={
                        "quantize_bounds": (minx, miny, maxx, maxy),
                        "extents": TILE_EXTENT,
                        "y_coord_down": False,
                    },
                )
                tiles.append((zxy_to_tileid(z, x, y), gzip.compress(mvt, mtime=0)))
        print(f"zoom {z}: done")

    tiles.sort(key=lambda t: t[0])
    with out.open("wb") as f:
        writer = Writer(f)
        for tile_id, data in tiles:
            writer.write_tile(tile_id, data)
        writer.finalize(
            {
                "tile_type": TileType.MVT,
                "tile_compression": Compression.GZIP,
                "min_zoom": MIN_ZOOM,
                "max_zoom": MAX_ZOOM,
                "min_lon_e7": -1800000000,
                "min_lat_e7": -850511287,
                "max_lon_e7": 1800000000,
                "max_lat_e7": 850511287,
                "center_zoom": 1,
                "center_lon_e7": 0,
                "center_lat_e7": 0,
            },
            {
                "name": "Airline Manager basemap",
                "attribution": "Natural Earth (public domain)",
                "vector_layers": [
                    {"id": layer.name, "fields": {}, "minzoom": MIN_ZOOM, "maxzoom": MAX_ZOOM}
                    for layer in layers
                ],
            },
        )
    print(f"wrote {len(tiles)} tiles to {out} ({out.stat().st_size / 1e6:.1f} MB)")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--src", type=Path, required=True, help="folder with Natural Earth GeoJSON files")
    parser.add_argument("--out", type=Path, required=True, help="output .pmtiles path")
    args = parser.parse_args()
    build(args.src, args.out)


if __name__ == "__main__":
    main()
