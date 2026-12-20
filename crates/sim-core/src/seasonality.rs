//! Season curves and the `seasonality.csv` loader.
//!
//! A season curve holds one demand multiplier per in-game month. Cities name
//! the curve their leisure demand follows; business demand uses the curve
//! named in `rules.toml`. See the gameplay design doc, "Route planning and
//! demand model".

use serde::Deserialize;

use crate::error::DataError;

const FILE: &str = "seasonality.csv";

/// The mean of a curve's 12 factors must lie within this band, so a curve
/// shifts demand between months without changing the yearly total much.
const MEAN_TOLERANCE: f64 = 0.05;

/// One named season curve.
#[derive(Debug, Clone, PartialEq)]
pub struct SeasonCurve {
    /// Key used by other data files, e.g. `europe_med`.
    pub name: String,
    /// Demand multiplier for months 1-12, January first.
    pub factors: [f64; 12],
}

#[derive(Deserialize)]
struct CurveRow {
    curve: String,
    month_1: f64,
    month_2: f64,
    month_3: f64,
    month_4: f64,
    month_5: f64,
    month_6: f64,
    month_7: f64,
    month_8: f64,
    month_9: f64,
    month_10: f64,
    month_11: f64,
    month_12: f64,
}

/// Parses the contents of `seasonality.csv`.
///
/// # Errors
/// [`DataError::Csv`] for malformed rows, [`DataError::OutOfRange`] for a
/// negative factor, a curve whose mean is not close to 1.0, or a duplicate name.
pub fn parse_seasonality_csv(csv_text: &str) -> Result<Vec<SeasonCurve>, DataError> {
    let mut reader = csv::Reader::from_reader(csv_text.as_bytes());
    let mut curves: Vec<SeasonCurve> = Vec::new();
    for row in reader.deserialize::<CurveRow>() {
        let row = row.map_err(|source| DataError::Csv { file: FILE, source })?;
        let factors = [
            row.month_1,
            row.month_2,
            row.month_3,
            row.month_4,
            row.month_5,
            row.month_6,
            row.month_7,
            row.month_8,
            row.month_9,
            row.month_10,
            row.month_11,
            row.month_12,
        ];
        let out_of_range = |reason: String| DataError::OutOfRange {
            file: FILE,
            field: format!("curve {}", row.curve),
            reason,
        };
        if factors.iter().any(|f| !f.is_finite() || *f < 0.0) {
            return Err(out_of_range("factors must be finite and >= 0".into()));
        }
        let mean = factors.iter().sum::<f64>() / 12.0;
        if (mean - 1.0).abs() > MEAN_TOLERANCE {
            return Err(out_of_range(format!(
                "mean factor is {mean:.3}; it must be within 1.0 ± {MEAN_TOLERANCE}"
            )));
        }
        if curves.iter().any(|c| c.name == row.curve) {
            return Err(out_of_range("duplicate curve name".into()));
        }
        curves.push(SeasonCurve {
            name: row.curve,
            factors,
        });
    }
    Ok(curves)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEADER: &str =
        "curve,month_1,month_2,month_3,month_4,month_5,month_6,month_7,month_8,month_9,month_10,month_11,month_12\n";

    #[test]
    fn parses_a_flat_curve() {
        let text = format!("{HEADER}flat,1,1,1,1,1,1,1,1,1,1,1,1\n");
        let curves = parse_seasonality_csv(&text).unwrap();
        assert_eq!(curves[0].name, "flat");
        assert_eq!(curves[0].factors[6], 1.0);
    }

    #[test]
    fn rejects_a_curve_that_inflates_the_year() {
        let text = format!("{HEADER}big,2,2,2,2,2,2,2,2,2,2,2,2\n");
        assert!(parse_seasonality_csv(&text).is_err());
    }
}
