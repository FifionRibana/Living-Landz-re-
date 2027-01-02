//! The moon of the wolves. It follows the real moon, on average: the true one is at most half a
//! day away.

use crate::ground::chance;

const DAY: f64 = 86_400.0;
/// The new moon of January 6th 2000, in seconds since 1970, and the days from one to the next.
const NEW_MOON: f64 = 947_168_400.0;
const MONTH_DAYS: f64 = 29.530_588_853;
/// The moon has six types, and this is one of them.
const ONE_IN: f32 = 6.0;

/// Whether the night of `now` is one of the three around a full moon of the wolves. A night goes
/// from noon to noon.
pub fn is_wolf_moon(now: f64) -> bool {
    let moon = ((now - NEW_MOON) / (MONTH_DAYS * DAY)).floor();
    let full = NEW_MOON + (moon + 0.5) * MONTH_DAYS * DAY;
    let night = |at: f64| ((at - DAY / 2.0) / DAY).floor();
    (night(now) - night(full)).abs() <= 1.0 && chance(&[moon as i64, 6]) < 1.0 / ONE_IN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_nights_around_one_full_moon_in_six() {
        // The evenings of twenty years from 2027, and the first one of each moon of the wolves.
        let evenings: Vec<f64> = (0..20 * 365).map(|day| 1_798_754_400.0 + f64::from(day) * DAY).collect();
        let lit: Vec<f64> = evenings.into_iter().filter(|at| is_wolf_moon(*at)).collect();
        let firsts: Vec<f64> = lit.iter().copied().filter(|at| !is_wolf_moon(at - DAY)).collect();
        assert_eq!(lit.len(), firsts.len() * 3);
        // 247 full moons.
        assert!((30..=53).contains(&firsts.len()), "{}", firsts.len());
        println!("the first ones: {:?}", &firsts[..4]);
        // The true full moon of December 24th 2026, 1:28, is the middle of the night before.
        let full = 1_798_075_680.0;
        for at in &firsts {
            let months = (at + DAY + 6.0 * 3600.0 - full) / (MONTH_DAYS * DAY);
            assert!((months - months.round()).abs() * MONTH_DAYS < 1.3, "{at}");
        }
    }
}
