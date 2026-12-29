//! Existing armor refinement calculation.
/// Returns (DEF, RES) in the same operation order as ro_core.py.
pub fn armor_bonus(refine: i32, level: i32) -> Result<(f64, i32), &'static str> {
    if !(0..=20).contains(&refine) {
        return Err("refine outside 0..=20");
    }
    let units: i32 = (0..refine).map(|step| 1 + step / 4).sum();
    Ok(match level {
        1 => (f64::from(units), 0),
        2 => {
            let defense = (f64::from(units) * 1.2 * 10.0).round_ties_even() / 10.0;
            (defense, refine * 2)
        }
        _ => (0.0, 0),
    })
}
