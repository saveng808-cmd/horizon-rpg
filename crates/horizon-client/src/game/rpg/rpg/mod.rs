//! Horizon RPG Edition (Hytale-inspired ARPG layer built natively on Horizon's Rust engine).
//!
//! Provides 4 playable classes (Warrior, Mage, Rogue, Paladin), 16 active skills,
//! directional Dodge Roll with i-frames, leveling & 5 scalable attributes, action combos,
//! dynamic quests, RPG Boss encounters with Epic/Legendary loot, persistent per-world saves,
//! `/rpg` chat commands, and a Hytale-style HUD overlay.
pub(in crate::game) mod classes;
pub(in crate::game) mod combat;
pub(in crate::game) mod commands;
pub(in crate::game) mod hud;
pub(in crate::game) mod state;

pub(in crate::game) use state::{RpgBridge, RpgEngine};

#[cfg(test)]
mod tests {
    use super::classes::RpgClass;
    use super::state::{QuestKind, RpgProfile, RpgQuest, RpgStat};

    #[test]
    fn leveling_awards_three_stat_points_and_scales_stats() {
        let mut p = RpgProfile::default();
        assert_eq!(p.level, 1);
        assert_eq!(p.stat_points, 3);
        let needed = p.xp_for_next_level();
        let gained = p.add_xp(needed + 10);
        assert_eq!(gained, 1);
        assert_eq!(p.level, 2);
        assert_eq!(p.stat_points, 6);
        assert_eq!(p.xp, 10);

        let spent = p.spend_stat(RpgStat::Vit, 2);
        assert_eq!(spent, 2);
        assert_eq!(p.stat_points, 4);
        assert!(p.bonus_max_health() > 4.0);
    }

    #[test]
    fn all_four_classes_have_four_distinct_skills_and_aliases() {
        assert_eq!(RpgClass::from_name("guerrero"), Some(RpgClass::Warrior));
        assert_eq!(RpgClass::from_name("mago"), Some(RpgClass::Mage));
        assert_eq!(RpgClass::from_name("picaro"), Some(RpgClass::Rogue));
        assert_eq!(RpgClass::from_name("paladin"), Some(RpgClass::Paladin));
        for class in RpgClass::ALL {
            let skills = class.skills();
            assert_eq!(skills[0].key, "Z");
            assert_eq!(skills[1].key, "X");
            assert_eq!(skills[2].key, "C");
            assert_eq!(skills[3].key, "V");
            assert!(skills[3].is_ultimate);
        }
    }

    #[test]
    fn quest_stages_cycle_through_all_four_types_and_scale() {
        let q0 = RpgQuest::for_stage(0);
        let q1 = RpgQuest::for_stage(1);
        let q2 = RpgQuest::for_stage(2);
        let q3 = RpgQuest::for_stage(3);
        let q4 = RpgQuest::for_stage(4);
        assert_eq!(q0.kind, QuestKind::SlayAny);
        assert_eq!(q1.kind, QuestKind::CastSkills);
        assert_eq!(q2.kind, QuestKind::SlayUndead);
        assert_eq!(q3.kind, QuestKind::SlayBoss);
        assert_eq!(q4.kind, QuestKind::SlayAny);
        assert!(q4.reward_xp > q0.reward_xp);
    }

    #[test]
    fn profile_json_roundtrip_persists_cleanly() {
        let mut p = RpgProfile::default();
        p.class = RpgClass::Mage;
        p.add_xp(500);
        p.spend_stat(RpgStat::Int, 3);
        let json = serde_json::to_string(&p).expect("serialize");
        let loaded: RpgProfile = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(loaded.class, RpgClass::Mage);
        assert_eq!(loaded.level, p.level);
        assert_eq!(loaded.int_stat, p.int_stat);
    }
}
