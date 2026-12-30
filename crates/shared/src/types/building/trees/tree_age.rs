use bincode::{Decode, Encode};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Encode, Decode)]
pub enum TreeAge {
    Sapling, // 0-5 ans - petit
    Young,   // 5-20 ans - moyen
    Adult,   // 20-50 ans - grand
    Mature,  // 50-100 ans - très grand
    Ancient, // 100-200 ans - énorme
    Secular, // 200+ ans - géant légendaire
}

impl TreeAge {
    pub fn get_tree_age(age: u32) -> TreeAge {
        match age {
            (0..5) => TreeAge::Sapling,
            (5..20) => TreeAge::Young,
            (20..50) => TreeAge::Adult,
            (50..100) => TreeAge::Mature,
            (100..200) => TreeAge::Ancient,
            (200..) => TreeAge::Secular,
        }
    }

    pub fn to_name(&self) -> String {
        format!("{:?}", self).to_lowercase()
    }

    pub fn iter() -> impl Iterator<Item = TreeAge> {
        [
            TreeAge::Sapling,
            TreeAge::Young,
            TreeAge::Adult,
            TreeAge::Mature,
            TreeAge::Ancient,
            // TreeAge::Secular,
        ]
        .into_iter()
    }

    pub fn to_index(&self) -> usize {
        match self {
            TreeAge::Sapling => 0,
            TreeAge::Young => 1,
            TreeAge::Adult => 2,
            TreeAge::Mature => 3,
            TreeAge::Ancient => 4,
            _ => 4,
            // TreeAge::Secular => 5,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::TreeAge;

    #[test]
    fn trees_grow_in_order() {
        let ages: Vec<_> = [2, 10, 30, 70, 150].map(TreeAge::get_tree_age).to_vec();
        assert_eq!(ages, TreeAge::iter().collect::<Vec<_>>());
        assert_eq!(ages[2], TreeAge::Adult);
        assert!(ages.iter().enumerate().all(|(i, age)| age.to_index() == i));
    }
}
