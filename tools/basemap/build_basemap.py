"""Builds the offline vector basemap (PMTiles) from Natural Earth GeoJSON.

The output is a single PMTiles archive of Mapbox Vector Tiles (zoom 0-6)
with three layers:

* ``land``       - land polygons (``ne_110m_land`` for z0-1, ``ne_50m_land`` above)
* ``lakes``      - large lakes (``ne_50m_lakes``), drawn over land
* ``boundaries`` - land boundaries between countries
  (``ne_50m_admin_0_boundary_lines_land``) plus the lines claimed by a party to
  a dispute (``ne_50m_admin_0_boundary_lines_disputed_areas``). The ``kind``
  property is ``international`` or ``disputed``, see ``BOUNDARY_KINDS``.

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

# Maps Natural Earth's FEATURECLA to the `kind` property of a boundary. Every line
# that is not a settled international boundary is "disputed", whoever controls or
# claims the area, so the map takes no side. An unknown class stops the build: it
# must be classified here on purpose. The spelling is Natural Earth's.
BOUNDARY_KINDS = {
    "International boundary (verify)": "international",
    "Disputed (please verify)": "disputed",
    "Line of control (please verify)": "disputed",
    "Indefinite (please verify)": "disputed",
    "Indeterminant frontier": "disputed",
    "Claim boundary": "disputed",
    "Breakaway": "disputed",
    "Elusive frontier": "disputed",
}


def to_mercator(coords: np.ndarray) -> np.ndarray:
    """Projects an (N, 2) array of lon/lat degrees to Web Mercator metres."""
    lon = np.radians(coords[:, 0])
    lat = np.radians(np.clip(coords[:, 1], -MAX_LAT_DEG, MAX_LAT_DEG))
    x = EARTH_RADIUS_M * lon
    y = EARTH_RADIUS_M * np.log(np.tan(math.pi / 4.0 + lat / 2.0))
    return np.column_stack([x, y])


def load_features(path: Path) -> list[tuple]:
    """Loads a GeoJSON file as (geometry in Web Mercator, properties) pairs."""
    with path.open(encoding="utf-8") as f:
        data = json.load(f)
    features = []
    for feature in data["features"]:
        geom = shape(feature["geometry"])
        if geom.is_empty:
            continue
        geom = shapely.transform(geom, to_mercator)
        if not geom.is_valid:
            geom = shapely.make_valid(geom)
        features.append((geom, feature["properties"]))
    return features


def load_layer(path: Path) -> list:
    """Loads a GeoJSON file and returns its geometries in Web Mercator."""
    return [geom for geom, _ in load_features(path)]


def load_boundaries(paths: list[Path]) -> dict[str, list]:
    """Loads boundary lines and groups their geometries by `kind`."""
    by_kind = {kind: [] for kind in sorted(set(BOUNDARY_KINDS.values()))}
    for path in paths:
        for geom, properties in load_features(path):
            by_kind[BOUNDARY_KINDS[properties["FEATURECLA"]]].append(geom)
    return by_kind


def tile_bounds(z: int, x: int, y: int) -> tuple[float, float, float, float]:
    """Returns the Web Mercator bounds (minx, miny, maxx, maxy) of a tile."""
    size = 2.0 * WORLD_HALF_M / (1 << z)
    minx = -WORLD_HALF_M + x * size
    maxy = WORLD_HALF_M - y * size
    return (minx, maxy - size, minx + size, maxy)


class Layer:
    """One group of features with a spatial index and per-zoom simplified copies.

    Every feature of the group carries the same `properties`. Groups that share
    a `name` end up in one vector-tile layer.
    """

    def __init__(
        self,
        name: str,
        dim: int,
        geoms_by_zoom: dict[int, list],
        properties: dict[str, str] | None = None,
    ):
        self.name = name
        self.dim = dim
        self.properties = properties or {}
        self.geoms_by_zoom = geoms_by_zoom
        self.trees = {z: STRtree(g) for z, g in geoms_by_zoom.items()}

    def features(self, z: int, clip_box) -> list[dict]:
        geoms = self.geoms_by_zoom[z]
        out = []
        for idx in sorted(self.trees[z].query(clip_box)):
            clipped = keep_dimension(shapely.clip_by_rect(geoms[idx], *clip_box.bounds), self.dim)
            if clipped is None:
                continue
            out.append({"geometry": clipped.wkt, "properties": self.properties})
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
    boundaries = load_boundaries(
        [
            src / "ne_50m_admin_0_boundary_lines_land.geojson",
            src / "ne_50m_admin_0_boundary_lines_disputed_areas.geojson",
        ]
    )

    zooms = range(MIN_ZOOM, MAX_ZOOM + 1)
    layers = [
        Layer("land", 2, {z: simplified(land_lo if z < 2 else land_hi, z) for z in zooms}),
        Layer("lakes", 2, {z: simplified(lakes, z) for z in zooms}),
    ]
    for kind, lines in boundaries.items():
        layers.append(
            Layer("boundaries", 1, {z: simplified(lines, z) for z in zooms}, {"kind": kind})
        )
    # Vector-tile layer names with their property fields, in drawing order.
    fields_by_name = {
        layer.name: {field: "String" for field in layer.properties} for layer in layers
    }

    tiles: list[tuple[int, bytes]] = []
    for z in zooms:
        n = 1 << z
        buffer_m = BUFFER_PX * 2.0 * WORLD_HALF_M / (256 * n)
        for x in range(n):
            for y in range(n):
                minx, miny, maxx, maxy = tile_bounds(z, x, y)
                clip_box = box(minx - buffer_m, miny - buffer_m, maxx + buffer_m, maxy + buffer_m)
                features_by_name = {name: [] for name in fields_by_name}
                for layer in layers:
                    features_by_name[layer.name].extend(layer.features(z, clip_box))
                payload = [
                    {"name": name, "features": feats}
                    for name, feats in features_by_name.items()
                    if feats
                ]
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
                    {"id": name, "fields": fields, "minzoom": MIN_ZOOM, "maxzoom": MAX_ZOOM}
                    for name, fields in fields_by_name.items()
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
