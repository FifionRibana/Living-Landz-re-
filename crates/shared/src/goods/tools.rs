use super::value;

/// A tool of the domain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tool {
    pub id: u64,
    pub item: i32,
    pub quality: f64,
    pub condition: f64,
    /// Who has it in hand.
    pub holder: Option<u64>,
    /// The player gave it to them: nobody else takes it.
    pub chosen: bool,
    /// The one who has it is at work with it.
    pub busy: bool,
}

impl Tool {
    pub fn value(&self) -> f64 {
        value(self.quality, self.condition)
    }

    /// Whether someone among `people` may take it.
    fn is_free_for(&self, person: u64, people: &[u64]) -> bool {
        self.holder.is_none_or(|holder| {
            holder == person || !self.chosen && (!self.busy || people.contains(&holder))
        })
    }
}

/// Who takes which tool: the first of `people` chooses first. Each keeps what the player gave
/// them, else takes the best one left. The one in hand wins when they are alike.
pub fn share_tools(people: &[u64], tools: &[Tool]) -> Vec<Option<Tool>> {
    let usable = |tool: &&Tool| tool.condition > 0.0;
    let mut left: Vec<Tool> = tools.iter().filter(usable).copied().collect();
    people
        .iter()
        .map(|&person| {
            let mine = |tool: &Tool| tool.holder == Some(person);
            let best = left
                .iter()
                .enumerate()
                .filter(|(_, tool)| tool.is_free_for(person, people))
                .max_by(|(_, a), (_, b)| {
                    let given = |tool: &Tool| mine(tool) && tool.chosen;
                    (given(a).cmp(&given(b)))
                        .then(a.value().total_cmp(&b.value()))
                        .then(mine(a).cmp(&mine(b)))
                        // Then the oldest.
                        .then(b.id.cmp(&a.id))
                })
                .map(|(i, _)| i);
            best.map(|i| left.swap_remove(i))
        })
        .collect()
}
