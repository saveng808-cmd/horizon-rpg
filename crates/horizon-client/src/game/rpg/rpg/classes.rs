//! RPG classes and active skill definitions for Horizon RPG Edition.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub(in crate::game) enum RpgClass {
    #[default]
    Warrior,
    Mage,
    Rogue,
    Paladin,
}

#[derive(Clone, Copy, Debug)]
pub(in crate::game) struct SkillDef {
    pub id: &'static str,
    pub key: &'static str,
    pub name: &'static str,
    pub short_name: &'static str,
    pub description: &'static str,
    pub mana_cost: f32,
    pub cooldown_ticks: u32,
    pub is_ultimate: bool,
    pub color: [u8; 3],
}

impl RpgClass {
    #[allow(dead_code)]
    pub const ALL: [RpgClass; 4] = [
        RpgClass::Warrior,
        RpgClass::Mage,
        RpgClass::Rogue,
        RpgClass::Paladin,
    ];

    pub fn from_name(input: &str) -> Option<Self> {
        match input.trim().to_ascii_lowercase().as_str() {
            "warrior" | "guerrero" | "war" => Some(Self::Warrior),
            "mage" | "mago" | "wizard" => Some(Self::Mage),
            "rogue" | "picaro" | "pícaro" | "assassin" | "asesino" => Some(Self::Rogue),
            "paladin" | "paladín" | "pala" => Some(Self::Paladin),
            _ => None,
        }
    }

    #[allow(dead_code)]
    pub fn id(self) -> &'static str {
        match self {
            Self::Warrior => "warrior",
            Self::Mage => "mage",
            Self::Rogue => "rogue",
            Self::Paladin => "paladin",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Warrior => "Guerrero",
            Self::Mage => "Mago",
            Self::Rogue => "Picaro",
            Self::Paladin => "Paladin",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Warrior => "Campeon de Hierro",
            Self::Mage => "Archimago Elemental",
            Self::Rogue => "Sombra Letal",
            Self::Paladin => "Guardian Solar",
        }
    }

    pub fn passive_desc(self) -> &'static str {
        match self {
            Self::Warrior => "+15% Vida, +12% Dano Melee, robo de vida en combos",
            Self::Mage => "+40% Mana Max, regen rapida de Mana, +22% poder de hechizos",
            Self::Rogue => "+18% Crit, +35% Dano Crit, Dodge mas agil",
            Self::Paladin => "+10% Vida, regen pasiva de Vida, +30% dano a no-muertos",
        }
    }

    pub fn accent_rgb(self) -> [u8; 3] {
        match self {
            Self::Warrior => [235, 86, 68],
            Self::Mage => [88, 168, 255],
            Self::Rogue => [186, 104, 245],
            Self::Paladin => [250, 204, 72],
        }
    }

    pub fn base_max_mana(self) -> f32 {
        match self {
            Self::Warrior => 80.0,
            Self::Mage => 140.0,
            Self::Rogue => 95.0,
            Self::Paladin => 115.0,
        }
    }

    pub fn base_mana_regen_per_sec(self) -> f32 {
        match self {
            Self::Warrior => 4.5,
            Self::Mage => 9.5,
            Self::Rogue => 6.0,
            Self::Paladin => 6.5,
        }
    }

    pub fn dodge_stamina_cost(self) -> f32 {
        match self {
            Self::Rogue => 24.0,
            Self::Warrior => 34.0,
            Self::Mage | Self::Paladin => 30.0,
        }
    }

    pub fn dodge_cooldown_ticks(self) -> u32 {
        match self {
            Self::Rogue => 24,   // 1.2s
            Self::Warrior => 36, // 1.8s
            Self::Mage | Self::Paladin => 32,
        }
    }

    pub fn skills(self) -> [SkillDef; 4] {
        match self {
            Self::Warrior => [
                SkillDef {
                    id: "whirlwind",
                    key: "Z",
                    name: "Torbellino",
                    short_name: "Torb.",
                    description: "Corte circular 360 que dana y empuja enemigos cercanos",
                    mana_cost: 18.0,
                    cooldown_ticks: 80, // 4s
                    is_ultimate: false,
                    color: [235, 96, 72],
                },
                SkillDef {
                    id: "warcry",
                    key: "X",
                    name: "Grito de Guerra",
                    short_name: "Grito",
                    description: "+35% dano 8s, cura vida y recupera Stamina",
                    mana_cost: 22.0,
                    cooldown_ticks: 200, // 10s
                    is_ultimate: false,
                    color: [245, 166, 52],
                },
                SkillDef {
                    id: "earthslam",
                    key: "C",
                    name: "Salto Sismico",
                    short_name: "Sismo",
                    description: "Onda expansiva que lanza enemigos por los aires",
                    mana_cost: 30.0,
                    cooldown_ticks: 180, // 9s
                    is_ultimate: false,
                    color: [196, 132, 74],
                },
                SkillDef {
                    id: "titans_wrath",
                    key: "V",
                    name: "Ira del Titan",
                    short_name: "TITAN",
                    description: "ULTIMATE: Explosion titanica en area + furia 12s",
                    mana_cost: 50.0,
                    cooldown_ticks: 480, // 24s
                    is_ultimate: true,
                    color: [255, 62, 62],
                },
            ],
            Self::Mage => [
                SkillDef {
                    id: "firebolt",
                    key: "Z",
                    name: "Bola de Fuego",
                    short_name: "Fuego",
                    description: "Explosion ignea donde apuntas hasta 18 bloques",
                    mana_cost: 18.0,
                    cooldown_ticks: 60, // 3s
                    is_ultimate: false,
                    color: [255, 118, 42],
                },
                SkillDef {
                    id: "frost_nova",
                    key: "X",
                    name: "Nova Glacial",
                    short_name: "Hielo",
                    description: "Congela y frena a todos los enemigos en 6.5 bloques",
                    mana_cost: 26.0,
                    cooldown_ticks: 160, // 8s
                    is_ultimate: false,
                    color: [98, 212, 255],
                },
                SkillDef {
                    id: "arcane_lightning",
                    key: "C",
                    name: "Tormenta Arcana",
                    short_name: "Rayo",
                    description: "Invoca rayos reales sobre enemigos en 11 bloques",
                    mana_cost: 38.0,
                    cooldown_ticks: 220, // 11s
                    is_ultimate: false,
                    color: [148, 132, 255],
                },
                SkillDef {
                    id: "meteor_cataclysm",
                    key: "V",
                    name: "Cataclismo",
                    short_name: "METEOR",
                    description: "ULTIMATE: Lluvia de explosiones y fuego arcano",
                    mana_cost: 65.0,
                    cooldown_ticks: 520, // 26s
                    is_ultimate: true,
                    color: [255, 86, 178],
                },
            ],
            Self::Rogue => [
                SkillDef {
                    id: "shadow_strike",
                    key: "Z",
                    name: "Corte Sombrio",
                    short_name: "Corte",
                    description: "Estocada letal con critico garantizado al frente",
                    mana_cost: 15.0,
                    cooldown_ticks: 60, // 3s
                    is_ultimate: false,
                    color: [188, 98, 255],
                },
                SkillDef {
                    id: "phantom_step",
                    key: "X",
                    name: "Paso Fantasma",
                    short_name: "Paso",
                    description: "Evasion breve + 6s de criticos potenciados y velocidad",
                    mana_cost: 20.0,
                    cooldown_ticks: 140, // 7s
                    is_ultimate: false,
                    color: [120, 224, 198],
                },
                SkillDef {
                    id: "blade_flurry",
                    key: "C",
                    name: "Lluvia de Dagas",
                    short_name: "Dagas",
                    description: "Rafaga de cortes en cono frontal a 7.5 bloques",
                    mana_cost: 28.0,
                    cooldown_ticks: 160, // 8s
                    is_ultimate: false,
                    color: [232, 92, 168],
                },
                SkillDef {
                    id: "shadow_dance",
                    key: "V",
                    name: "Danza Sombria",
                    short_name: "DANZA",
                    description: "ULTIMATE: Cadena de golpes criticos a todos en 9 bloques",
                    mana_cost: 50.0,
                    cooldown_ticks: 440, // 22s
                    is_ultimate: true,
                    color: [168, 66, 255],
                },
            ],
            Self::Paladin => [
                SkillDef {
                    id: "holy_smite",
                    key: "Z",
                    name: "Martillo Sagrado",
                    short_name: "Mart.",
                    description: "Impacto solar (x2 contra no-muertos) con destello",
                    mana_cost: 18.0,
                    cooldown_ticks: 80, // 4s
                    is_ultimate: false,
                    color: [255, 214, 74],
                },
                SkillDef {
                    id: "divine_heal",
                    key: "X",
                    name: "Luz Sanadora",
                    short_name: "Cura",
                    description: "Restaura gran cantidad de vida y purifica heridas",
                    mana_cost: 28.0,
                    cooldown_ticks: 180, // 9s
                    is_ultimate: false,
                    color: [112, 242, 148],
                },
                SkillDef {
                    id: "consecration",
                    key: "C",
                    name: "Consagracion",
                    short_name: "Suelo",
                    description: "Anillo sagrado que dana enemigos y te cura por golpe",
                    mana_cost: 34.0,
                    cooldown_ticks: 200, // 10s
                    is_ultimate: false,
                    color: [255, 184, 64],
                },
                SkillDef {
                    id: "divine_judgment",
                    key: "V",
                    name: "Juicio Divino",
                    short_name: "JUICIO",
                    description: "ULTIMATE: Rayos sagrados + curacion total + escudo",
                    mana_cost: 58.0,
                    cooldown_ticks: 540, // 27s
                    is_ultimate: true,
                    color: [255, 240, 128],
                },
            ],
        }
    }
}
