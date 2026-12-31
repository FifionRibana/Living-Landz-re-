use super::WEAR;

/// Units of one item, at one place, that are alike.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pile {
    pub quantity: i32,
    pub quality: f64,
    pub freshness: f64,
}

impl Pile {
    /// Fresh goods.
    pub fn fresh(quantity: i32, quality: f64) -> Self {
        Self { quantity, quality, freshness: 100.0 }
    }

    /// Of the same item and at the same place, they can be put together.
    pub fn joins(&self, other: &Self) -> bool {
        (self.quality - other.quality).abs() <= WEAR.stack.quality_gap
            && (self.freshness - other.freshness).abs() <= WEAR.stack.freshness_gap
    }

    pub fn with(self, other: Self) -> Self {
        let mean = |a, b| mean([(self.quantity, a), (other.quantity, b)]);
        Self {
            quantity: self.quantity + other.quantity,
            quality: mean(self.quality, other.quality),
            freshness: mean(self.freshness, other.freshness),
        }
    }
}

/// The mean of values, each counted so many times. 0 for nothing.
pub fn mean(parts: impl IntoIterator<Item = (i32, f64)>) -> f64 {
    let (sum, count) = parts.into_iter().fold((0.0, 0.0), |(sum, count), (times, value)| {
        (sum + f64::from(times) * value, count + f64::from(times))
    });
    if count > 0.0 { sum / count } else { 0.0 }
}

/// What to take from which pile: the least fresh first, never under the quality asked for. Less
/// than `wanted` when there is not enough.
pub fn pick(piles: &[Pile], mut wanted: i32, least: f64) -> Vec<(usize, i32)> {
    let mut order: Vec<usize> = (0..piles.len()).filter(|&i| piles[i].quality >= least).collect();
    order.sort_by(|&a, &b| piles[a].freshness.total_cmp(&piles[b].freshness));
    let mut picked = Vec::new();
    for i in order {
        let taken = piles[i].quantity.min(wanted);
        if taken > 0 {
            picked.push((i, taken));
            wanted -= taken;
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn store(piles: &mut Vec<Pile>, new: Pile) {
        match piles.iter_mut().find(|pile| pile.joins(&new)) {
            Some(pile) => *pile = pile.with(new),
            None => piles.push(new),
        }
    }

    fn take(piles: &mut Vec<Pile>, wanted: i32, least: f64) -> (i32, f64) {
        let picked = pick(piles, wanted, least);
        let quality = mean(picked.iter().map(|&(i, taken)| (taken, piles[i].quality)));
        for &(i, taken) in &picked {
            piles[i].quantity -= taken;
        }
        piles.retain(|pile| pile.quantity > 0);
        (picked.iter().map(|&(_, taken)| taken).sum(), quality)
    }

    /// See `tests/data/goods.py`.
    #[test]
    fn piles_join_and_empty_as_in_the_reference() {
        let same = |a: f64, b: &Value| assert!((a - b.as_f64().unwrap()).abs() < 1e-6, "{a} {b}");
        let file: Value = serde_json::from_str(include_str!("../../tests/data/goods.json")).unwrap();
        let mut piles = Vec::new();
        for step in file["piles"].as_array().unwrap() {
            let number = |i: usize| step["in"][i].as_f64().unwrap();
            if step["does"] == "store" {
                let (quality, freshness) = (number(1), number(2));
                store(&mut piles, Pile { quantity: number(0) as i32, quality, freshness });
            } else {
                let (count, quality) = take(&mut piles, number(0) as i32, number(1));
                same(count.into(), &step["got"][0]);
                same(quality, &step["got"][1]);
            }
            let after = step["after"].as_array().unwrap();
            assert_eq!(piles.len(), after.len());
            for (pile, wanted) in piles.iter().zip(after) {
                same(pile.quantity.into(), &wanted[0]);
                same(pile.quality, &wanted[1]);
                same(pile.freshness, &wanted[2]);
            }
        }
    }

    #[test]
    fn no_unit_appears_nor_gets_lost_in_ten_thousand_moves() {
        let mut state = 1u64;
        let mut draw = |below: u64| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (state >> 33) % below
        };
        // Three places, and all that ever came in or went out.
        let (mut places, mut count) = ([vec![], vec![], vec![]], 0);
        for _ in 0..10_000 {
            let place = draw(3) as usize;
            let (quantity, quality) = (1 + draw(30) as i32, draw(101) as f64);
            match draw(3) {
                0 => {
                    let freshness = draw(101) as f64;
                    store(&mut places[place], Pile { quantity, quality, freshness });
                    count += quantity;
                }
                1 => {
                    let (taken, got) = take(&mut places[place], quantity, quality);
                    assert!(taken <= quantity && (taken == 0 || got >= quality - 1e-9));
                    count -= taken;
                }
                _ => {
                    let from = places[place].clone();
                    for (i, quantity) in pick(&from, quantity, quality) {
                        places[place][i].quantity -= quantity;
                        store(&mut places[(place + 1) % 3], Pile { quantity, ..from[i] });
                    }
                    places[place].retain(|pile| pile.quantity > 0);
                }
            }
            let all = places.iter().flatten();
            assert_eq!(all.clone().map(|pile| pile.quantity).sum::<i32>(), count);
            assert!(all.clone().all(|pile| pile.quantity > 0
                && (0.0..=100.0).contains(&pile.quality)
                && (0.0..=100.0).contains(&pile.freshness)));
        }
        assert!(count > 0);
    }

    #[test]
    fn stars_go_by_halves() {
        let shown = [0.0, 28.0, 47.0, 66.0, 89.0, 100.0].map(crate::goods::stars);
        assert_eq!(shown, [0.0, 1.5, 2.5, 3.5, 4.5, 5.0]);
    }
}
