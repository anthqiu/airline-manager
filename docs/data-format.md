# Data file format

Base game data lives in `data/`. CSV files have a header row with `snake_case`
column names; TOML files document each key in a comment above it.

## `airports.csv`

One row per airport, sorted by `iata_code`. Generated from
[OurAirports](https://ourairports.com/data/) (public domain) by
`tools/airports/extract_airports.py`: airports of type `large_airport` with
scheduled service and an IATA code.

| Column | Type | Unit / range | Meaning |
| --- | --- | --- | --- |
| `iata_code` | string | 3 letters, unique | Airport key used by every other data file |
| `icao_code` | string | 4 letters or empty | ICAO location indicator |
| `name` | string | | Display name |
| `municipality` | string | may be empty | City or town served |
| `iso_country` | string | ISO 3166-1 alpha-2 | Country |
| `latitude_deg` | float | -90..=90 | Latitude of the airport reference point, degrees north |
| `longitude_deg` | float | -180..=180 | Longitude, degrees east |
| `elevation_ft` | integer | may be empty | Field elevation in feet |

## `prototype.toml`

Settings of the M0 technical prototype (demo route network and placeholder
turn). Every key is documented in the file. It will be replaced by
`rules.toml` in M1.

## Map basemap

`ui/public/map/basemap.pmtiles` is a vector-tile archive built from
[Natural Earth](https://www.naturalearthdata.com/) (public domain) by
`tools/basemap/build_basemap.py`. See [`tools/basemap/README.md`](../tools/basemap/README.md).
