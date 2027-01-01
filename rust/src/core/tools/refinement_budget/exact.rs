//! Exact expectations for both policy evaluation and material accounting.
use num_bigint::BigInt;
pub(super) use num_rational::BigRational as Amount;
use num_traits::{One, Zero};

pub(super) fn integer(n: u64) -> Amount {
    Amount::from_integer(n.into())
}

pub(super) fn probability(weight: u64, range: u64) -> Amount {
    Amount::new(weight.into(), range.into())
}

/// Solve (I - P) or its transpose. Proper policies have a nonsingular
/// transient block. Eliminate only nonzero entries and share the pivots
/// between the cost and attempt columns. A tiny pivot is still exact.
pub(super) fn solve<const K: usize>(
    mut rows: Vec<Vec<Amount>>,
    mut rhs: Vec<[Amount; K]>,
) -> Result<Vec<[Amount; K]>, &'static str> {
    let n = rows.len();
    for i in 0..n {
        let pivot = (i..n)
            .find(|&j| !rows[j][i].is_zero())
            .ok_or("unreachableGoal")?;
        rows.swap(i, pivot);
        rhs.swap(i, pivot);
        let scale = rows[i][i].clone();
        let (done, pending) = rows.split_at_mut(i + 1);
        let (values, remaining) = rhs.split_at_mut(i + 1);
        let mut terms = Vec::new();
        for (j, x) in done[i].iter_mut().enumerate().skip(i + 1) {
            if !x.is_zero() {
                *x /= &scale;
                terms.push((j, &*x));
            }
        }
        for x in &mut values[i] {
            *x /= &scale;
        }
        for (row, value) in pending.iter_mut().zip(remaining) {
            if row[i].is_zero() {
                continue;
            }
            let factor = std::mem::take(&mut row[i]);
            for &(k, x) in &terms {
                row[k] -= &factor * x;
            }
            for (out, x) in value.iter_mut().zip(&values[i]) {
                *out -= &factor * x;
            }
        }
    }
    for i in (0..n).rev() {
        let (values, solved) = rhs.split_at_mut(i + 1);
        for (factor, future) in rows[i][i + 1..].iter().zip(solved) {
            if factor.is_zero() {
                continue;
            }
            for (out, x) in values[i].iter_mut().zip(future.iter()) {
                *out -= factor * x;
            }
        }
    }
    if rhs.iter().flatten().any(|x| x < &Amount::zero()) {
        return Err("invalidRule");
    }
    Ok(rhs)
}

/// Quantities keep their existing two-decimal, ties-to-even presentation.
/// This projection never participates in pricing or policy comparison.
pub(super) fn quantity(value: &Amount) -> String {
    let scaled = value.numer() * 100u32;
    let d = value.denom();
    let mut units = &scaled / d;
    let rem = (scaled % d) * 2u32;
    if &rem > d || (&rem == d && (&units % 2u32).is_one()) {
        units += 1u32;
    }
    let whole = &units / 100u32;
    let fraction: BigInt = units % 100u32;
    format!("{whole}.{fraction:02}")
}
