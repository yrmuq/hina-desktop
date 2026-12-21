use emojis::Group;

pub const GROUPS: &[(Group, &str, &str)] = &[
    (Group::SmileysAndEmotion, "😀", "Smileys"),
    (Group::PeopleAndBody, "👋", "People"),
    (Group::AnimalsAndNature, "🌿", "Nature"),
    (Group::FoodAndDrink, "🍎", "Food"),
    (Group::TravelAndPlaces, "🏠", "Places"),
    (Group::Activities, "🎯", "Activities"),
    (Group::Objects, "💻", "Objects"),
    (Group::Symbols, "⭐", "Symbols"),
    (Group::Flags, "🏁", "Flags"),
];

pub fn list_emojis(group_idx: usize, query: &str, limit: usize) -> Vec<&'static str> {
    let q = query.trim().to_ascii_lowercase();
    if !q.is_empty() {
        return emojis::iter()
            .filter(|e| {
                e.name().to_ascii_lowercase().contains(&q)
                    || e.shortcodes().any(|s| s.to_ascii_lowercase().contains(&q))
            })
            .take(limit)
            .map(|e| e.as_str())
            .collect();
    }
    let group = GROUPS.get(group_idx).map(|g| g.0).unwrap_or(Group::Objects);
    group.emojis().take(limit).map(|e| e.as_str()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn emoji_catalog_covers_groups_and_search() {
        assert!(emojis::iter().count() > 1800);
        let hits = list_emojis(0, "house", 20);
        assert!(!hits.is_empty());
        assert!(!list_emojis(6, "", 40).is_empty());
    }
}
