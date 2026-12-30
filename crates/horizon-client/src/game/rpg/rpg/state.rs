//! Persistent RPG progression, quests, bosses, loot rarities, and client/server bridge.
use super::classes::RpgClass;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::game) enum RpgStat {
    Str,
    Dex,
    Int,
    Vit,
    Lck,
}

impl RpgStat {
    pub fn from_name(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "str" | "fuerza" | "strength" => Some(Self::Str),
            "dex" | "destreza" | "dexterity" | "agi" => Some(Self::Dex),
            "int" | "inteligencia" | "intelligence" => Some(Self::Int),
            "vit" | "vitalidad" | "vitality" | "hp" => Some(Self::Vit),
            "lck" | "suerte" | "luck" => Some(Self::Lck),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Str => "STR (Fuerza)",
            Self::Dex => "DEX (Destreza)",
            Self::Int => "INT (Inteligencia)",
            Self::Vit => "VIT (Vitalidad)",
            Self::Lck => "LCK (Suerte)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(in crate::game) enum QuestKind {
    SlayAny,
    SlayUndead,
    CastSkills,
    SlayBoss,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(in crate::game) struct RpgQuest {
    pub title: String,
    pub objective: String,
    pub kind: QuestKind,
    pub progress: u32,
    pub target: u32,
    pub reward_xp: u64,
    pub reward_gold: u64,
    pub tier: u32,
}

impl RpgQuest {
    pub fn for_stage(stage: u32) -> Self {
        let cycle = stage % 4;
        let tier = stage / 4 + 1;
        match cycle {
            0 => {
                let target = 5 + (tier - 1) * 3;
                Self {
                    title: format!("Cazador del Reino {}", roman(tier)),
                    objective: format!("Derrota {target} criaturas"),
                    kind: QuestKind::SlayAny,
                    progress: 0,
                    target,
                    reward_xp: 120 * u64::from(tier),
                    reward_gold: 60 * u64::from(tier),
                    tier,
                }
            }
            1 => {
                let target = 4 + (tier - 1) * 2;
                Self {
                    title: format!("Maestro Arcano {}", roman(tier)),
                    objective: format!("Lanza {target} habilidades (Z/X/C/V)"),
                    kind: QuestKind::CastSkills,
                    progress: 0,
                    target,
                    reward_xp: 150 * u64::from(tier),
                    reward_gold: 75 * u64::from(tier),
                    tier,
                }
            }
            2 => {
                let target = 6 + (tier - 1) * 3;
                Self {
                    title: format!("Purga de la Noche {}", roman(tier)),
                    objective: format!("Elimina {target} monstruos hostiles"),
                    kind: QuestKind::SlayUndead,
                    progress: 0,
                    target,
                    reward_xp: 220 * u64::from(tier),
                    reward_gold: 110 * u64::from(tier),
                    tier,
                }
            }
            _ => Self {
                title: format!("Matador de Jefes {}", roman(tier)),
                objective: "Derrota 1 Jefe RPG (/rpg boss o K->B)".to_owned(),
                kind: QuestKind::SlayBoss,
                progress: 0,
                target: 1,
                reward_xp: 420 * u64::from(tier),
                reward_gold: 250 * u64::from(tier),
                tier,
            },
        }
    }
}

fn roman(n: u32) -> String {
    match n {
        1 => "I".into(),
        2 => "II".into(),
        3 => "III".into(),
        4 => "IV".into(),
        5 => "V".into(),
        other => other.to_string(),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(in crate::game) struct RpgProfile {
    pub class: RpgClass,
    pub level: u32,
    pub xp: u64,
    pub gold: u64,
    pub stat_points: u32,
    pub str_stat: u32,
    pub dex_stat: u32,
    pub int_stat: u32,
    pub vit_stat: u32,
    pub lck_stat: u32,
    pub total_kills: u64,
    pub bosses_slain: u32,
    pub quest_stage: u32,
    pub active_quest: RpgQuest,
}

impl Default for RpgProfile {
    fn default() -> Self {
        Self {
            class: RpgClass::Warrior,
            level: 1,
            xp: 0,
            gold: 25,
            stat_points: 3,
            str_stat: 2,
            dex_stat: 2,
            int_stat: 2,
            vit_stat: 2,
            lck_stat: 1,
            total_kills: 0,
            bosses_slain: 0,
            quest_stage: 0,
            active_quest: RpgQuest::for_stage(0),
        }
    }
}

impl RpgProfile {
    pub fn xp_for_next_level(&self) -> u64 {
        let lv = u64::from(self.level.max(1));
        100 + (lv - 1) * 75 + (lv - 1) * (lv - 1) * 20
    }

    pub fn max_mana(&self) -> f32 {
        self.class.base_max_mana()
            + (self.level.saturating_sub(1) as f32) * 6.0
            + (self.int_stat as f32) * 8.0
    }

    pub fn mana_regen_per_tick(&self) -> f32 {
        let per_sec = self.class.base_mana_regen_per_sec() + (self.int_stat as f32) * 0.45;
        per_sec / 20.0
    }

    pub fn max_stamina(&self) -> f32 {
        100.0 + (self.dex_stat as f32) * 5.0
    }

    pub fn stamina_regen_per_tick(&self) -> f32 {
        let per_sec = 16.0 + (self.dex_stat as f32) * 0.9;
        per_sec / 20.0
    }

    pub fn bonus_max_health(&self) -> f32 {
        let class_bonus = match self.class {
            RpgClass::Warrior => 4.0,
            RpgClass::Paladin => 2.0,
            RpgClass::Mage | RpgClass::Rogue => 0.0,
        };
        class_bonus + (self.vit_stat as f32) * 1.0 + ((self.level.saturating_sub(1)) as f32) * 0.5
    }

    pub fn melee_damage_multiplier(&self, combo: u32, warcry_active: bool) -> f32 {
        let class_mult = match self.class {
            RpgClass::Warrior => 1.12,
            RpgClass::Rogue => 1.08,
            RpgClass::Paladin => 1.05,
            RpgClass::Mage => 0.95,
        };
        let stat_bonus = match self.class {
            RpgClass::Rogue => (self.dex_stat as f32) * 0.055 + (self.str_stat as f32) * 0.025,
            _ => (self.str_stat as f32) * 0.06 + (self.dex_stat as f32) * 0.015,
        };
        let level_bonus = (self.level.saturating_sub(1) as f32) * 0.04;
        let combo_bonus = (combo.min(20) as f32) * 0.02;
        let buff = if warcry_active { 0.35 } else { 0.0 };
        class_mult * (1.0 + stat_bonus + level_bonus + combo_bonus + buff)
    }

    pub fn spell_power(&self) -> f32 {
        let class_mult = match self.class {
            RpgClass::Mage => 1.22,
            RpgClass::Paladin => 1.10,
            RpgClass::Warrior | RpgClass::Rogue => 1.0,
        };
        let primary = match self.class {
            RpgClass::Warrior => self.str_stat as f32,
            RpgClass::Mage => self.int_stat as f32,
            RpgClass::Rogue => self.dex_stat as f32,
            RpgClass::Paladin => (self.str_stat as f32) * 0.5 + (self.int_stat as f32) * 0.5,
        };
        class_mult * (1.0 + primary * 0.075 + (self.level.saturating_sub(1) as f32) * 0.07)
    }

    pub fn crit_chance(&self, phantom_active: bool) -> f32 {
        if phantom_active {
            return 1.0;
        }
        let base = match self.class {
            RpgClass::Rogue => 0.22,
            RpgClass::Warrior => 0.08,
            RpgClass::Mage => 0.10,
            RpgClass::Paladin => 0.09,
        };
        (base + (self.dex_stat as f32) * 0.015 + (self.lck_stat as f32) * 0.012).min(0.75)
    }

    pub fn crit_multiplier(&self) -> f32 {
        match self.class {
            RpgClass::Rogue => 1.85,
            RpgClass::Warrior => 1.55,
            RpgClass::Mage => 1.60,
            RpgClass::Paladin => 1.55,
        }
    }

    pub fn add_xp(&mut self, amount: u64) -> u32 {
        self.xp = self.xp.saturating_add(amount);
        let mut gained_levels = 0;
        while self.xp >= self.xp_for_next_level() {
            self.xp -= self.xp_for_next_level();
            self.level = self.level.saturating_add(1);
            self.stat_points = self.stat_points.saturating_add(3);
            gained_levels += 1;
        }
        gained_levels
    }

    pub fn spend_stat(&mut self, stat: RpgStat, points: u32) -> u32 {
        let spent = points.min(self.stat_points);
        if spent == 0 {
            return 0;
        }
        self.stat_points -= spent;
        match stat {
            RpgStat::Str => self.str_stat += spent,
            RpgStat::Dex => self.dex_stat += spent,
            RpgStat::Int => self.int_stat += spent,
            RpgStat::Vit => self.vit_stat += spent,
            RpgStat::Lck => self.lck_stat += spent,
        }
        spent
    }

    pub fn load_from(world_root: &Path) -> Self {
        let path = world_root.join("horizon_rpg.json");
        std::fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str::<Self>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_to(&self, world_root: &Path) {
        if world_root
            .file_name()
            .is_some_and(|n| n == ".horizon-title")
        {
            return;
        }
        let path = world_root.join("horizon_rpg.json");
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

#[derive(Clone, Debug)]
pub(in crate::game) struct RpgPopup {
    pub text: String,
    pub color: [u8; 3],
    pub ticks_left: u32,
    pub max_ticks: u32,
    pub banner: bool,
}

#[derive(Clone, Debug)]
pub(in crate::game) struct RpgBossHud {
    pub entity_id: u32,
    pub name: String,
    pub level: u32,
    pub health: f32,
    pub max_health: f32,
}

#[derive(Clone, Debug)]
pub(in crate::game) struct RpgSoundCue {
    pub sound: String,
    pub volume: f32,
    pub pitch: f32,
}

#[derive(Clone, Debug)]
pub(in crate::game) enum RpgAction {
    CastSkill(usize),
    Dodge,
    SpendStat(RpgStat, u32),
    SetClass(RpgClass),
    SummonBoss(Option<u32>),
    HealFull,
}

#[derive(Clone, Debug)]
pub(in crate::game) struct RpgHudSnapshot {
    pub active: bool,
    pub class: RpgClass,
    pub level: u32,
    pub xp: u64,
    pub xp_next: u64,
    pub gold: u64,
    pub stat_points: u32,
    pub str_stat: u32,
    pub dex_stat: u32,
    pub int_stat: u32,
    pub vit_stat: u32,
    pub lck_stat: u32,
    pub health: f32,
    pub max_health: f32,
    pub mana: f32,
    pub max_mana: f32,
    pub stamina: f32,
    pub max_stamina: f32,
    pub skill_cooldowns: [u32; 4],
    pub skill_max_cooldowns: [u32; 4],
    pub dodge_cooldown: u32,
    pub dodge_max_cooldown: u32,
    pub combo: u32,
    #[allow(dead_code)]
    pub combo_ticks: u32,
    pub warcry_ticks: u32,
    pub phantom_ticks: u32,
    pub total_kills: u64,
    pub bosses_slain: u32,
    pub quest: RpgQuest,
    pub active_boss: Option<RpgBossHud>,
    pub popups: Vec<RpgPopup>,
}

impl Default for RpgHudSnapshot {
    fn default() -> Self {
        let profile = RpgProfile::default();
        let skills = profile.class.skills();
        Self {
            active: false,
            class: profile.class,
            level: profile.level,
            xp: profile.xp,
            xp_next: profile.xp_for_next_level(),
            gold: profile.gold,
            stat_points: profile.stat_points,
            str_stat: profile.str_stat,
            dex_stat: profile.dex_stat,
            int_stat: profile.int_stat,
            vit_stat: profile.vit_stat,
            lck_stat: profile.lck_stat,
            health: 20.0,
            max_health: 20.0,
            mana: profile.max_mana(),
            max_mana: profile.max_mana(),
            stamina: profile.max_stamina(),
            max_stamina: profile.max_stamina(),
            skill_cooldowns: [0; 4],
            skill_max_cooldowns: [
                skills[0].cooldown_ticks,
                skills[1].cooldown_ticks,
                skills[2].cooldown_ticks,
                skills[3].cooldown_ticks,
            ],
            dodge_cooldown: 0,
            dodge_max_cooldown: profile.class.dodge_cooldown_ticks(),
            combo: 0,
            combo_ticks: 0,
            warcry_ticks: 0,
            phantom_ticks: 0,
            total_kills: 0,
            bosses_slain: 0,
            quest: profile.active_quest,
            active_boss: None,
            popups: Vec::new(),
        }
    }
}

/// Thread-safe bridge held on `integrated::Flags` between client window and server thread.
#[derive(Default)]
pub(in crate::game) struct RpgBridge {
    pub pending_actions: VecDeque<RpgAction>,
    pub pending_sounds: VecDeque<RpgSoundCue>,
    pub snapshot: RpgHudSnapshot,
}

/// Per-`Game` RPG state (simulation on server thread, UI state on client window).
pub(in crate::game) struct RpgEngine {
    pub loaded: bool,
    pub dirty: bool,
    pub save_cooldown: u32,
    pub profile: RpgProfile,
    pub mana: f32,
    pub stamina: f32,
    pub skill_cooldowns: [u32; 4],
    pub dodge_cooldown: u32,
    pub combo: u32,
    #[allow(dead_code)]
    pub combo_ticks: u32,
    pub warcry_ticks: u32,
    pub phantom_ticks: u32,
    pub paladin_regen_ticks: u32,
    pub rng_state: u64,
    pub active_boss: Option<RpgBossHud>,
    pub popups: Vec<RpgPopup>,
    /// Client-side UI state: whether the RPG Character Sheet (`K`) is open.
    pub menu_open: bool,
    /// Client-side local dodge cooldown guard for instant responsive dash feel.
    pub client_dodge_cd: u32,
}

impl Default for RpgEngine {
    fn default() -> Self {
        let profile = RpgProfile::default();
        let mana = profile.max_mana();
        let stamina = profile.max_stamina();
        Self {
            loaded: false,
            dirty: false,
            save_cooldown: 0,
            profile,
            mana,
            stamina,
            skill_cooldowns: [0; 4],
            dodge_cooldown: 0,
            combo: 0,
            combo_ticks: 0,
            warcry_ticks: 0,
            phantom_ticks: 0,
            paladin_regen_ticks: 0,
            rng_state: 0x9E37_79B9_7F4A_7C15,
            active_boss: None,
            popups: Vec::new(),
            menu_open: false,
            client_dodge_cd: 0,
        }
    }
}

impl RpgEngine {
    pub fn next_f32(&mut self) -> f32 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        ((x >> 40) as f32) / ((1u64 << 24) as f32)
    }

    pub fn push_popup(&mut self, text: impl Into<String>, color: [u8; 3], ticks: u32, banner: bool) {
        if self.popups.len() >= 6 {
            self.popups.remove(0);
        }
        self.popups.push(RpgPopup {
            text: text.into(),
            color,
            ticks_left: ticks,
            max_ticks: ticks,
            banner,
        });
    }

    pub fn build_snapshot(&self, health: f32, max_health: f32) -> RpgHudSnapshot {
        let skills = self.profile.class.skills();
        RpgHudSnapshot {
            active: true,
            class: self.profile.class,
            level: self.profile.level,
            xp: self.profile.xp,
            xp_next: self.profile.xp_for_next_level(),
            gold: self.profile.gold,
            stat_points: self.profile.stat_points,
            str_stat: self.profile.str_stat,
            dex_stat: self.profile.dex_stat,
            int_stat: self.profile.int_stat,
            vit_stat: self.profile.vit_stat,
            lck_stat: self.profile.lck_stat,
            health,
            max_health,
            mana: self.mana,
            max_mana: self.profile.max_mana(),
            stamina: self.stamina,
            max_stamina: self.profile.max_stamina(),
            skill_cooldowns: self.skill_cooldowns,
            skill_max_cooldowns: [
                skills[0].cooldown_ticks,
                skills[1].cooldown_ticks,
                skills[2].cooldown_ticks,
                skills[3].cooldown_ticks,
            ],
            dodge_cooldown: self.dodge_cooldown,
            dodge_max_cooldown: self.profile.class.dodge_cooldown_ticks(),
            combo: self.combo,
            combo_ticks: self.combo_ticks,
            warcry_ticks: self.warcry_ticks,
            phantom_ticks: self.phantom_ticks,
            total_kills: self.profile.total_kills,
            bosses_slain: self.profile.bosses_slain,
            quest: self.profile.active_quest.clone(),
            active_boss: self.active_boss.clone(),
            popups: self.popups.clone(),
        }
    }
}
