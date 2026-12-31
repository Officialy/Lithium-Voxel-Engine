//! Shared nearest-rank statistics for centimetre measurements.
use crate::Result;

/// Mean, median and 99th percentile, in milliseconds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Summary {
    pub mean: f64,
    pub median: f64,
    pub p99: f64,
}

pub(crate) fn summary(mut samples: Vec<f64>) -> Result<Summary> {
    if samples.is_empty() {
        return Err("no timing samples".into());
    }
    samples.sort_by(f64::total_cmp);
    // Match the nearest-rank convention in scripts/cm_b05_bench.py.
    let at = |percent: usize| samples[(samples.len() * percent).div_ceil(100) - 1];
    Ok(Summary {
        mean: samples.iter().sum::<f64>() / samples.len() as f64,
        median: at(50),
        p99: at(99),
    })
}

#[test]
fn timing_percentiles_use_nearest_rank() -> Result<()> {
    let stats = summary((1..=300).rev().map(f64::from).collect())?;
    assert_eq!((stats.mean, stats.median, stats.p99), (150.5, 150.0, 297.0));
    Ok(())
}
