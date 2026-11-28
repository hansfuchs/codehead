use super::SPARK;

/// BUCKETS buckets of SPAN seconds up to NOW; empty: `·`.
pub(super) fn spark_over(samples: &[(u64, u64)], buckets: usize, span: u64, now: u64) -> String {
    if buckets == 0 || span == 0 {
        return String::new();
    }

    let mut totals = vec![0u64; buckets];
    let start = now.saturating_sub(span);

    for &(at, tok) in samples {
        if at > start {
            let i = ((u128::from(at - start) * buckets as u128 / u128::from(span)) as usize).min(buckets - 1);

            totals[i] += tok;
        }
    }

    let max = totals.iter().copied().max().unwrap_or(0).max(1);

    totals
        .iter()
        .map(|&total| {
            if total == 0 {
                '·'
            } else {
                SPARK[((total * 7) / max) as usize]
            }
        })
        .collect()
}
