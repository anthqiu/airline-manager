# Basemap builder

Builds `ui/public/map/basemap.pmtiles`, the offline world map, from
[Natural Earth](https://www.naturalearthdata.com/) GeoJSON (public domain).

The archive holds Mapbox Vector Tiles for zoom 0-6 with three layers:
`land`, `lakes` and `boundaries`. It is about 1 MB.

Each boundary has a `kind`: `international` for settled borders (drawn solid), or
`disputed` for disputed borders, lines of control, undefined borders, breakaway
areas and the lines claimed by each party (drawn dashed). The map does not take a
side: it uses Natural Earth's default classes, not its per-country points of view.

## Rebuild

```sh
python -m venv .venv
.venv/bin/pip install -r tools/basemap/requirements.txt

# Natural Earth GeoJSON, as published in github.com/nvkelso/natural-earth-vector
# (the committed archive was built from commit ca96624a56bd078437bca8184e78163e5039ad19).
mkdir -p /tmp/natural-earth
for f in ne_110m_land ne_50m_land ne_50m_lakes ne_50m_admin_0_boundary_lines_land \
  ne_50m_admin_0_boundary_lines_disputed_areas; do
  curl -sSfL -o /tmp/natural-earth/$f.geojson \
    https://raw.githubusercontent.com/nvkelso/natural-earth-vector/ca96624a56bd078437bca8184e78163e5039ad19/geojson/$f.geojson
done

.venv/bin/python tools/basemap/build_basemap.py --src /tmp/natural-earth --out ui/public/map/basemap.pmtiles
```

The build is deterministic: the same inputs give a byte-identical archive.
