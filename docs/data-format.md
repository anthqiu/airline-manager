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

## `cities.csv`

One row per city, sorted by `city_code`. Cities are the demand side of the
model: passengers travel between cities, and a city can have several airports.
Populations are rounded metropolitan figures compiled for this project; the
three indices are design assumptions to be tuned.

| Column | Type | Unit / range | Meaning |
| --- | --- | --- | --- |
| `city_code` | string | unique | City key, usually the IATA metropolitan code (`LON`, `PAR`) |
| `name` | string | | Display name |
| `iso_country` | string | ISO 3166-1 alpha-2 | Country |
| `region` | string | | Region key; M1 uses `europe` only |
| `latitude_deg` | float | -90..=90 | City centre latitude |
| `longitude_deg` | float | -180..=180 | City centre longitude |
| `population_thousands` | integer | > 0 | Metropolitan population in thousands |
| `income_index` | float | > 0, 1.0 = reference | Income per head |
| `business_index` | float | > 0, 1.0 = average | Business travel generated and attracted |
| `tourism_index` | float | > 0, 1.0 = average | Leisure attractiveness |
| `season_curve` | string | a `curve` of `seasonality.csv` | Monthly profile of leisure demand |
| `airport_codes` | string | space-separated IATA codes | Airports serving the city; each airport belongs to at most one city |

## `seasonality.csv`

One row per season curve: `curve` (key) and `month_1` .. `month_12`, the
demand multiplier of each in-game month (January first). The 12 factors must
average 1.0 ± 0.05. Business demand uses the curve named in `rules.toml`;
leisure demand on a city pair uses the mean of the two cities' curves.

## `aircraft_types.csv`

One row per aircraft type. Names are fictional; parameters are modelled on
real aircraft.

| Column | Type | Unit / range | Meaning |
| --- | --- | --- | --- |
| `type_code` | string | unique | Type key used by scenarios |
| `name` | string | | Display name |
| `family` | string | | Family key; each family in a fleet adds a fixed monthly cost |
| `seats_max` | integer | >= seats_standard | Most seats the cabin can hold |
| `seats_standard` | integer | > 0 | Seats in the single-class layout used in M1 |
| `range_km` | integer | km, > 0 | Range with a full load |
| `cruise_kmh` | integer | km/h, > 0 | Cruise speed |
| `fuel_kg_per_hour` | integer | kg/h | Average fuel burn per block hour |
| `mtow_kg` | integer | kg, > 0 | Maximum take-off weight (landing and navigation fees) |
| `min_runway_m` | integer | m | Shortest usable runway (not checked yet: there is no runway data) |
| `min_turnaround_minutes` | integer | minutes | Shortest turnaround |
| `maintenance_cents_per_block_hour` | integer | cents | Maintenance cost per block hour |
| `list_price_cents` | integer | cents, > 0 | New-aircraft price |
| `dry_lease_cents_per_month` | integer | cents, > 0 | Market dry-lease rent |

## `rules.toml`

Every tunable number of the simulation: demand model, share model, fares and
booking, operations, unit costs, service presets, fleet, finance and the
internal economy. Each key is documented in the file with its unit and range.

## `scenarios/*.toml`

A starting position: the player airline, its fleet and routes (by airport and
type codes), sandbox settings and an optional script of player actions by turn.
`m1_europe.toml` is the M1 test scenario used by `sim-cli run` and the
determinism tests.

## `prototype.toml`

Settings of the M0 technical prototype (demo route network and placeholder
turn). Every key is documented in the file. It only drives the map demo of
the desktop app and goes away when the app switches to the M1 world.

## Map basemap

`ui/public/map/basemap.pmtiles` is a vector-tile archive built from
[Natural Earth](https://www.naturalearthdata.com/) (public domain) by
`tools/basemap/build_basemap.py`. See [`tools/basemap/README.md`](../tools/basemap/README.md).
