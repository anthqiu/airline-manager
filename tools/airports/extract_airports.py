"""Extracts the base airport list (data/airports.csv) from OurAirports.

Keeps airports that OurAirports classifies as ``large_airport`` with scheduled
service and an IATA code. OurAirports data is in the public domain.

Usage::

    python extract_airports.py --src airports.csv --out ../../data/airports.csv

Rows are sorted by IATA code so that the output is stable between runs.
"""

from __future__ import annotations

import argparse
import csv
from pathlib import Path

COLUMNS = [
    "iata_code",
    "icao_code",
    "name",
    "municipality",
    "iso_country",
    "latitude_deg",
    "longitude_deg",
    "elevation_ft",
]


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--src", type=Path, required=True, help="OurAirports airports.csv")
    parser.add_argument("--out", type=Path, required=True, help="output CSV path")
    args = parser.parse_args()

    with args.src.open(encoding="utf-8", newline="") as f:
        rows = [
            r
            for r in csv.DictReader(f)
            if r["type"] == "large_airport" and r["scheduled_service"] == "yes" and r["iata_code"].strip()
        ]
    rows.sort(key=lambda r: r["iata_code"])

    seen: set[str] = set()
    with args.out.open("w", encoding="utf-8", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(COLUMNS)
        for r in rows:
            code = r["iata_code"].strip()
            if code in seen:
                continue
            seen.add(code)
            writer.writerow(
                [
                    code,
                    r["icao_code"].strip(),
                    r["name"].strip(),
                    r["municipality"].strip(),
                    r["iso_country"].strip(),
                    f"{float(r['latitude_deg']):.6f}",
                    f"{float(r['longitude_deg']):.6f}",
                    r["elevation_ft"].strip(),
                ]
            )
    print(f"wrote {len(seen)} airports to {args.out}")


if __name__ == "__main__":
    main()
