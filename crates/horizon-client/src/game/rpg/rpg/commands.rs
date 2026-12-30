//! `/rpg` chat command suite for Horizon RPG Edition.
use super::super::Game;
use super::classes::RpgClass;
use super::state::RpgStat;
use horizon_client::text::Text;

impl Game<'_> {
    /// Intercepts `/rpg ...` commands before Brigadier so players can control every RPG system from chat.
    pub(in crate::game) fn try_run_rpg_command(&mut self, command: &str) -> Option<bool> {
        let trimmed = command.trim().trim_start_matches('/');
        let mut parts = trimmed.split_whitespace();
        let head = parts.next()?;
        if !head.eq_ignore_ascii_case("rpg") {
            return None;
        }

        let sub = parts.next().unwrap_or("help").to_ascii_lowercase();
        match sub.as_str() {
            "help" | "?" => {
                self.feedback_unbroadcast(Text::from(
                    "=== HORIZON RPG (Estilo Hytale) ===",
                ));
                self.feedback_unbroadcast(Text::from(
                    "Controles: [R] Dodge Roll | [Z][X][C][V] Habilidades | [K] Menu Personaje",
                ));
                self.feedback_unbroadcast(Text::from(
                    "/rpg class <guerrero|mago|picaro|paladin> — Cambiar de clase",
                ));
                self.feedback_unbroadcast(Text::from(
                    "/rpg stat <str|dex|int|vit|lck> [n] — Asignar puntos de atributo",
                ));
                self.feedback_unbroadcast(Text::from(
                    "/rpg boss [nivel] — Invocar Jefe RPG con botin Epico/Legendario",
                ));
                self.feedback_unbroadcast(Text::from(
                    "/rpg stats | /rpg quest | /rpg heal — Ver stats, mision o curarte",
                ));
            }
            "class" | "clase" => {
                let Some(arg) = parts.next() else {
                    self.feedback_unbroadcast(Text::from(
                        "[RPG] Clases: guerrero (warrior), mago (mage), picaro (rogue), paladin",
                    ));
                    return Some(true);
                };
                if let Some(class) = RpgClass::from_name(arg) {
                    self.rpg_set_class(class);
                } else {
                    self.feedback_unbroadcast(Text::from(
                        "[RPG] Clase desconocida. Usa: guerrero, mago, picaro o paladin.",
                    ));
                }
            }
            "stat" | "stats" if sub == "stat" => {
                let Some(stat_arg) = parts.next() else {
                    self.feedback_unbroadcast(Text::from(
                        "[RPG] Uso: /rpg stat <str|dex|int|vit|lck> [cantidad]",
                    ));
                    return Some(true);
                };
                let Some(stat) = RpgStat::from_name(stat_arg) else {
                    self.feedback_unbroadcast(Text::from(
                        "[RPG] Atributo invalido. Usa: str, dex, int, vit o lck.",
                    ));
                    return Some(true);
                };
                let count = parts
                    .next()
                    .and_then(|s| s.parse::<u32>().ok())
                    .unwrap_or(1)
                    .max(1);
                let spent = self.rpg.profile.spend_stat(stat, count);
                if spent == 0 {
                    self.feedback_unbroadcast(Text::from(
                        "[RPG] No tienes puntos de atributo libres. Sube de nivel derrotando enemigos!",
                    ));
                } else {
                    self.rpg.dirty = true;
                    self.rpg_sync_player_attributes();
                    self.feedback_unbroadcast(Text::from(format!(
                        "[RPG] +{} a {} (Quedan {} puntos).",
                        spent,
                        stat.label(),
                        self.rpg.profile.stat_points
                    )));
                }
            }
            "stats" | "info" | "perfil" => {
                let (line1, line2) = {
                    let p = &self.rpg.profile;
                    (
                        format!(
                            "[RPG] {} ({}) | Nivel {} | XP {}/{} | Oro: {}",
                            p.class.display_name(),
                            p.class.title(),
                            p.level,
                            p.xp,
                            p.xp_for_next_level(),
                            p.gold
                        ),
                        format!(
                            "[RPG] STR:{} DEX:{} INT:{} VIT:{} LCK:{} | Libres: {} | Crit: {:.0}%",
                            p.str_stat,
                            p.dex_stat,
                            p.int_stat,
                            p.vit_stat,
                            p.lck_stat,
                            p.stat_points,
                            p.crit_chance(false) * 100.0
                        ),
                    )
                };
                self.feedback_unbroadcast(Text::from(line1));
                self.feedback_unbroadcast(Text::from(line2));
            }
            "quest" | "mision" => {
                let line = {
                    let q = &self.rpg.profile.active_quest;
                    format!(
                        "[RPG] Mision activa: {} — {} ({}/{}) | Recompensa: {} XP, {} Oro",
                        q.title, q.objective, q.progress, q.target, q.reward_xp, q.reward_gold
                    )
                };
                self.feedback_unbroadcast(Text::from(line));
            }
            "boss" | "jefe" => {
                let tier = parts.next().and_then(|s| s.parse::<u32>().ok());
                self.rpg_summon_boss(tier);
            }
            "heal" | "curar" => {
                self.rpg_heal_full();
            }
            "skill" | "habilidad" => {
                let slot = parts
                    .next()
                    .and_then(|s| s.parse::<usize>().ok())
                    .and_then(|n| n.checked_sub(1));
                if let Some(slot) = slot.filter(|&s| s < 4) {
                    self.rpg_cast_skill(slot);
                } else {
                    self.feedback_unbroadcast(Text::from(
                        "[RPG] Uso: /rpg skill <1|2|3|4> (o teclas Z, X, C, V)",
                    ));
                }
            }
            _ => {
                self.feedback_unbroadcast(Text::from(
                    "[RPG] Subcomando desconocido. Usa /rpg help para ver las opciones.",
                ));
            }
        }
        Some(true)
    }
}
