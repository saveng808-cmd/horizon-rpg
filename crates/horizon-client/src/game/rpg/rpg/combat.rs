//! Server-side RPG simulation: tick loop, active skills, dodge i-frames, combat scaling,
//! mob kills, XP/Gold/Loot rewards, quests, and RPG Bosses.
use super::super::*;
use super::classes::RpgClass;
use super::state::{QuestKind, RpgAction, RpgBossHud, RpgQuest, RpgSoundCue};
use horizon_client::items::ItemStack;
use horizon_client::mobs::{Damage, DamageKind};
use horizon_client::particles::{ParticleOptions, ParticleType};
use horizon_client::text::Text;
use horizon_core::geometry::{Vec3, trig};

fn look_dir(yaw: f32, pitch: f32) -> [f64; 3] {
    let y = f64::from(yaw * trig::DEG_TO_RAD);
    let p = f64::from(pitch * trig::DEG_TO_RAD);
    let cp = f64::from(trig::cos(p));
    [
        -f64::from(trig::sin(y)) * cp,
        -f64::from(trig::sin(p)),
        f64::from(trig::cos(y)) * cp,
    ]
}

fn is_undead_or_hostile(kind: &str) -> bool {
    matches!(
        kind,
        "minecraft:zombie"
            | "minecraft:skeleton"
            | "minecraft:stray"
            | "minecraft:bogged"
            | "minecraft:wither_skeleton"
            | "minecraft:husk"
            | "minecraft:drowned"
            | "minecraft:zombified_piglin"
            | "minecraft:zombie_villager"
            | "minecraft:phantom"
            | "minecraft:creeper"
            | "minecraft:spider"
            | "minecraft:cave_spider"
            | "minecraft:enderman"
            | "minecraft:witch"
            | "minecraft:blaze"
            | "minecraft:pillager"
            | "minecraft:vindicator"
            | "minecraft:ravager"
            | "minecraft:warden"
            | "minecraft:piglin_brute"
            | "minecraft:hoglin"
            | "minecraft:slime"
            | "minecraft:magma_cube"
    )
}

fn is_undead_only(kind: &str) -> bool {
    matches!(
        kind,
        "minecraft:zombie"
            | "minecraft:skeleton"
            | "minecraft:stray"
            | "minecraft:bogged"
            | "minecraft:wither_skeleton"
            | "minecraft:husk"
            | "minecraft:drowned"
            | "minecraft:zombified_piglin"
            | "minecraft:zombie_villager"
            | "minecraft:phantom"
    )
}

fn xp_for_mob(kind: &str, is_boss: bool, boss_level: u32) -> (u64, u64) {
    if is_boss {
        let lv = u64::from(boss_level.max(1));
        return (260 + lv * 85, 160 + lv * 55);
    }
    match kind {
        "minecraft:warden" | "minecraft:wither" | "minecraft:ender_dragon" => (600, 350),
        "minecraft:ravager" | "minecraft:elder_guardian" | "minecraft:piglin_brute" => (180, 95),
        "minecraft:blaze" | "minecraft:enderman" | "minecraft:wither_skeleton" | "minecraft:witch" => {
            (75, 40)
        }
        "minecraft:vindicator" | "minecraft:evoker" | "minecraft:ghast" | "minecraft:hoglin" => {
            (85, 45)
        }
        "minecraft:creeper"
        | "minecraft:skeleton"
        | "minecraft:zombie"
        | "minecraft:spider"
        | "minecraft:drowned"
        | "minecraft:husk"
        | "minecraft:stray"
        | "minecraft:pillager"
        | "minecraft:phantom" => (45, 22),
        _ => (20, 10),
    }
}

impl Game<'_> {
    pub(in crate::game) fn rpg_push_sound(&self, sound: &str, volume: f32, pitch: f32) {
        if let Some(serving) = self.serving.as_ref()
            && let Ok(mut bridge) = serving.rpg_bridge().lock()
        {
            if bridge.pending_sounds.len() < 16 {
                bridge.pending_sounds.push_back(RpgSoundCue {
                    sound: sound.to_owned(),
                    volume,
                    pitch,
                });
            }
        }
    }

    fn rpg_spawn_particles(
        &mut self,
        ptype: ParticleType,
        at: [f64; 3],
        spread: [f64; 3],
        speed: f64,
        count: i32,
    ) {
        let options = ParticleOptions::simple(ptype);
        self.particles
            .send_particles(&options, at, spread, speed, count.max(1) as u32);
        self.lan_send_particles(lan_particles::QueuedParticle {
            dimension: self.dim.id(),
            options: options.into(),
            state: None,
            at,
            spread,
            speed: [speed; 3],
            count: count.max(1),
            randomization: 0,
            force: true,
        });
    }

    fn rpg_send_chat(&mut self, msg: &str) {
        let text = Text::from(msg);
        self.feedback_unbroadcast(text);
    }

    /// Runs once per server tick (outside paused ticks) to advance RPG cooldowns,
    /// regen Mana/Stamina, process client RPG actions, update Boss HUD, and sync snapshot.
    pub(in crate::game) fn tick_rpg_server(&mut self) {
        if !self.rpg.loaded {
            self.rpg.profile = super::state::RpgProfile::load_from(&self.save.root);
            self.rpg.mana = self.rpg.profile.max_mana();
            self.rpg.stamina = self.rpg.profile.max_stamina();
            self.rpg.loaded = true;
        }

        // Find the integrated owner connection if running on the integrated server thread.
        let owner_conn = self.lan.as_ref().and_then(|host| {
            let owner_uuid = host.owner.as_ref().map(|o| o.uuid);
            host.hub
                .guests
                .iter()
                .find(|g| owner_uuid.is_none_or(|u| g.uuid == u))
                .map(|g| g.conn)
        });

        if let Some(conn) = owner_conn {
            let _ = self.as_guest_in_own_level(conn, |g| g.tick_rpg_acting_player());
        } else if self.player.is_some() {
            self.tick_rpg_acting_player();
        }
    }

    fn tick_rpg_acting_player(&mut self) {
        // 1. Drain actions sent from client window via `integrated::Flags::rpg`.
        let actions: Vec<RpgAction> = self
            .serving
            .as_ref()
            .and_then(|s| s.rpg_bridge().lock().ok())
            .map(|mut b| b.pending_actions.drain(..).collect())
            .unwrap_or_default();

        for action in actions {
            match action {
                RpgAction::CastSkill(slot) => self.rpg_cast_skill(slot),
                RpgAction::Dodge => self.rpg_apply_dodge_server(),
                RpgAction::SpendStat(stat, count) => {
                    let spent = self.rpg.profile.spend_stat(stat, count);
                    if spent > 0 {
                        self.rpg.dirty = true;
                        self.rpg_sync_player_attributes();
                        self.rpg.push_popup(
                            format!("+{} {}", spent, stat.label()),
                            [130, 245, 160],
                            50,
                            false,
                        );
                        self.rpg_push_sound("minecraft:entity.experience_orb.pickup", 0.8, 1.35);
                    }
                }
                RpgAction::SetClass(class) => self.rpg_set_class(class),
                RpgAction::SummonBoss(tier) => self.rpg_summon_boss(tier),
                RpgAction::HealFull => self.rpg_heal_full(),
            }
        }

        // 2. Sync max health attribute based on VIT + Class + Level.
        self.rpg_sync_player_attributes();

        // 3. Advance cooldowns, buffs, regen, popups.
        for cd in &mut self.rpg.skill_cooldowns {
            *cd = cd.saturating_sub(1);
        }
        self.rpg.dodge_cooldown = self.rpg.dodge_cooldown.saturating_sub(1);
        if self.rpg.combo_ticks > 0 {
            self.rpg.combo_ticks -= 1;
            if self.rpg.combo_ticks == 0 {
                self.rpg.combo = 0;
            }
        }
        self.rpg.warcry_ticks = self.rpg.warcry_ticks.saturating_sub(1);
        self.rpg.phantom_ticks = self.rpg.phantom_ticks.saturating_sub(1);

        let max_mana = self.rpg.profile.max_mana();
        self.rpg.mana = (self.rpg.mana + self.rpg.profile.mana_regen_per_tick()).min(max_mana);
        let max_stamina = self.rpg.profile.max_stamina();
        self.rpg.stamina =
            (self.rpg.stamina + self.rpg.profile.stamina_regen_per_tick()).min(max_stamina);

        // Paladin passive: gentle solar health regeneration every 4 seconds.
        if self.rpg.profile.class == RpgClass::Paladin {
            self.rpg.paladin_regen_ticks += 1;
            if self.rpg.paladin_regen_ticks >= 80 {
                self.rpg.paladin_regen_ticks = 0;
                self.rpg_heal_player(1.0);
            }
        }

        for popup in &mut self.rpg.popups {
            popup.ticks_left = popup.ticks_left.saturating_sub(1);
        }
        self.rpg.popups.retain(|p| p.ticks_left > 0);

        // 4. Track active RPG boss HP / cleanup if dead or despawned.
        if let Some(boss) = self.rpg.active_boss.as_mut() {
            if let Some(mob) = self.mobs.iter().find(|m| m.id == boss.entity_id && m.alive() && !m.removed) {
                boss.health = mob.health.max(0.0);
            } else {
                self.rpg.active_boss = None;
            }
        }

        // 5. Periodic persistence when dirty.
        if self.rpg.dirty {
            self.rpg.save_cooldown = self.rpg.save_cooldown.saturating_add(1);
            if self.rpg.save_cooldown >= 60 {
                self.rpg.profile.save_to(&self.save.root);
                self.rpg.dirty = false;
                self.rpg.save_cooldown = 0;
            }
        }

        // 6. Publish snapshot to client HUD bridge.
        let (hp, max_hp) = self.rpg_player_health_pair();
        let snapshot = self.rpg.build_snapshot(hp, max_hp);
        if let Some(serving) = self.serving.as_ref()
            && let Ok(mut bridge) = serving.rpg_bridge().lock()
        {
            bridge.snapshot = snapshot;
        }
    }

    pub(in crate::game) fn rpg_player_health_pair(&self) -> (f32, f32) {
        let Some(p) = self.player.as_ref() else {
            return (20.0, 20.0);
        };
        let hp = p.health.health();
        let max_hp = p
            .attribute_value("minecraft:max_health")
            .unwrap_or(20.0) as f32;
        (hp, max_hp.max(1.0))
    }

    pub(in crate::game) fn rpg_sync_player_attributes(&mut self) {
        let bonus_hp = f64::from(self.rpg.profile.bonus_max_health());
        let phantom_speed = if self.rpg.phantom_ticks > 0 { 0.035 } else { 0.0 };
        if let Some(p) = self.player.as_mut() {
            let _ = p.set_modifier(
                "minecraft:max_health",
                "horizon:rpg_vitality",
                bonus_hp,
                "add_value",
                bonus_hp > 0.0,
            );
            let _ = p.set_modifier(
                "minecraft:movement_speed",
                "horizon:rpg_phantom",
                phantom_speed,
                "add_value",
                phantom_speed > 0.0,
            );
        }
    }

    pub(in crate::game) fn rpg_heal_player(&mut self, amount: f32) {
        if amount <= 0.0 {
            return;
        }
        let (hp, max_hp) = self.rpg_player_health_pair();
        if hp <= 0.0 || hp >= max_hp {
            return;
        }
        let target = (hp + amount).min(max_hp);
        if let Some(p) = self.player.as_mut() {
            let _ = p.set_health(target, false);
        }
    }

    pub(in crate::game) fn rpg_heal_full(&mut self) {
        let (_, max_hp) = self.rpg_player_health_pair();
        if let Some(p) = self.player.as_mut() {
            let _ = p.set_health(max_hp, false);
        }
        self.rpg.mana = self.rpg.profile.max_mana();
        self.rpg.stamina = self.rpg.profile.max_stamina();
        self.rpg.skill_cooldowns = [0; 4];
        self.rpg.dodge_cooldown = 0;
        self.rpg
            .push_popup("Vida, Mana y Stamina restaurados", [120, 255, 168], 60, false);
        self.rpg_push_sound("minecraft:entity.player.levelup", 0.7, 1.4);
    }

    pub(in crate::game) fn rpg_set_class(&mut self, class: RpgClass) {
        self.rpg.profile.class = class;
        self.rpg.skill_cooldowns = [0; 4];
        self.rpg.mana = self.rpg.profile.max_mana();
        self.rpg.dirty = true;
        self.rpg.profile.save_to(&self.save.root);
        self.rpg_sync_player_attributes();
        self.rpg.push_popup(
            format!("CLASE: {} ({})", class.display_name(), class.title()),
            class.accent_rgb(),
            80,
            true,
        );
        self.rpg_push_sound("minecraft:block.amethyst_block.chime", 1.0, 1.1);
        self.rpg_send_chat(&format!(
            "[RPG] Ahora eres {} — Pasiva: {}",
            class.display_name(),
            class.passive_desc()
        ));
    }

    pub(in crate::game) fn rpg_apply_dodge_server(&mut self) {
        let cost = self.rpg.profile.class.dodge_stamina_cost();
        if self.rpg.dodge_cooldown > 0 || self.rpg.stamina < cost {
            return;
        }
        self.rpg.stamina = (self.rpg.stamina - cost).max(0.0);
        self.rpg.dodge_cooldown = self.rpg.profile.class.dodge_cooldown_ticks();
        if let Some(p) = self.player.as_mut() {
            // Brief RPG Dodge i-frames (0.55s)
            p.health.invulnerable_time = p.health.invulnerable_time.max(11);
            let at = [p.position.x, p.position.y + 0.5, p.position.z];
            self.rpg_spawn_particles(ParticleType::Cloud, at, [0.4, 0.2, 0.4], 0.08, 12);
        }
        self.rpg_push_sound("minecraft:entity.breeze.slide", 0.75, 1.35);
    }

    /// Scales player melee damage & crit by RPG Class, Level, STR/DEX, Combo, and Buffs.
    pub(in crate::game) fn rpg_modify_melee_hit(
        &mut self,
        target_kind: &str,
        amount: &mut f32,
        crit: &mut bool,
    ) {
        self.rpg.combo = (self.rpg.combo + 1).min(99);
        self.rpg.combo_ticks = 80; // 4 seconds to continue combo

        let mut mult = self
            .rpg
            .profile
            .melee_damage_multiplier(self.rpg.combo, self.rpg.warcry_ticks > 0);
        if self.rpg.profile.class == RpgClass::Paladin && is_undead_only(target_kind) {
            mult *= 1.30;
        }
        *amount *= mult;

        let roll = self.rpg.next_f32();
        let rpg_crit = roll < self.rpg.profile.crit_chance(self.rpg.phantom_ticks > 0);
        if rpg_crit && !*crit {
            *crit = true;
            *amount *= self.rpg.profile.crit_multiplier();
        } else if *crit {
            // Enhance vanilla jump-crit with class crit multiplier delta.
            *amount *= (self.rpg.profile.crit_multiplier() / 1.5).max(1.0);
        }

        // Warrior combo lifesteal every 3rd hit.
        if self.rpg.profile.class == RpgClass::Warrior && self.rpg.combo >= 3 && self.rpg.combo % 3 == 0 {
            self.rpg_heal_player(1.0);
        }

        if *crit {
            self.rpg.push_popup(
                format!("CRITICO {:.1}! (x{})", *amount, self.rpg.combo),
                [255, 214, 72],
                36,
                false,
            );
        }
    }

    /// Called whenever a mob dies from player melee OR RPG skill damage.
    pub(in crate::game) fn rpg_on_mob_killed(&mut self, mob_id: u32, kind: &str, at: [f64; 3]) {
        let is_boss = self
            .rpg
            .active_boss
            .as_ref()
            .is_some_and(|b| b.entity_id == mob_id);
        let boss_level = self
            .rpg
            .active_boss
            .as_ref()
            .map_or(self.rpg.profile.level, |b| b.level);
        if is_boss {
            self.rpg.active_boss = None;
            self.rpg.profile.bosses_slain = self.rpg.profile.bosses_slain.saturating_add(1);
        }

        let (base_xp, base_gold) = xp_for_mob(kind, is_boss, boss_level);
        let gold_bonus = 1.0 + (self.rpg.profile.lck_stat as f32) * 0.08;
        let gold = ((base_gold as f32) * gold_bonus).round() as u64;

        self.rpg.profile.total_kills = self.rpg.profile.total_kills.saturating_add(1);
        self.rpg.profile.gold = self.rpg.profile.gold.saturating_add(gold);
        let levels_gained = self.rpg.profile.add_xp(base_xp);
        self.rpg.dirty = true;

        self.rpg.push_popup(
            format!("+{} XP   +{} Oro", base_xp, gold),
            [180, 230, 255],
            45,
            false,
        );

        if levels_gained > 0 {
            self.rpg_on_level_up(at);
        }

        // Advance active RPG quest.
        let quest_match = match self.rpg.profile.active_quest.kind {
            QuestKind::SlayAny => true,
            QuestKind::SlayUndead => is_undead_or_hostile(kind),
            QuestKind::SlayBoss => is_boss,
            QuestKind::CastSkills => false,
        };
        if quest_match {
            self.rpg_advance_quest(at);
        }

        // Roll RPG bonus loot drop (guaranteed Epic/Legendary on Bosses!).
        self.rpg_roll_loot(is_boss);
    }

    fn rpg_on_level_up(&mut self, at: [f64; 3]) {
        self.rpg_sync_player_attributes();
        let (_, max_hp) = self.rpg_player_health_pair();
        if let Some(p) = self.player.as_mut() {
            let _ = p.set_health(max_hp, false);
        }
        self.rpg.mana = self.rpg.profile.max_mana();
        self.rpg.stamina = self.rpg.profile.max_stamina();
        self.rpg.profile.save_to(&self.save.root);
        self.rpg.dirty = false;

        let lv = self.rpg.profile.level;
        self.rpg.push_popup(
            format!("SUBISTE AL NIVEL {}! (+3 Puntos — Pulsa K)", lv),
            [255, 224, 92],
            90,
            true,
        );
        self.rpg_spawn_particles(ParticleType::TotemOfUndying, at, [0.8, 1.2, 0.8], 0.25, 36);
        self.rpg_push_sound("minecraft:entity.player.levelup", 1.0, 1.0);
        self.rpg_send_chat(&format!(
            "[RPG] ¡NIVEL {} ALCANZADO! Tienes {} puntos de atributo disponibles (pulsa K o usa /rpg stat).",
            lv, self.rpg.profile.stat_points
        ));
    }

    fn rpg_advance_quest(&mut self, at: [f64; 3]) {
        self.rpg.profile.active_quest.progress += 1;
        if self.rpg.profile.active_quest.progress >= self.rpg.profile.active_quest.target {
            let completed = self.rpg.profile.active_quest.clone();
            self.rpg.profile.gold += completed.reward_gold;
            let levels = self.rpg.profile.add_xp(completed.reward_xp);
            self.rpg.profile.quest_stage += 1;
            self.rpg.profile.active_quest = RpgQuest::for_stage(self.rpg.profile.quest_stage);
            self.rpg.dirty = true;

            self.rpg.push_popup(
                format!(
                    "MISION COMPLETADA: {} (+{} XP, +{} Oro)",
                    completed.title, completed.reward_xp, completed.reward_gold
                ),
                [112, 255, 168],
                95,
                true,
            );
            self.rpg_push_sound("minecraft:ui.toast.challenge_complete", 0.95, 1.0);
            self.rpg_send_chat(&format!(
                "[RPG] Mision '{}' completada! Nueva mision: {} ({})",
                completed.title,
                self.rpg.profile.active_quest.title,
                self.rpg.profile.active_quest.objective
            ));
            if levels > 0 {
                self.rpg_on_level_up(at);
            }
        }
    }

    fn rpg_roll_loot(&mut self, guaranteed_boss: bool) {
        let luck = (self.rpg.profile.lck_stat as f32) * 0.015;
        let roll = self.rpg.next_f32();
        let (rarity, color, item_id, count) = if guaranteed_boss {
            if roll < 0.35 + luck {
                ("LEGENDARIO", [255, 184, 48], "minecraft:netherite_ingot", 1)
            } else {
                ("EPICO", [198, 102, 255], "minecraft:diamond", 3)
            }
        } else if roll < 0.04 + luck * 0.6 {
            ("EPICO", [198, 102, 255], "minecraft:golden_apple", 1)
        } else if roll < 0.14 + luck {
            ("RARO", [96, 188, 255], "minecraft:emerald", 2)
        } else if roll < 0.24 + luck {
            ("COMUN", [185, 235, 185], "minecraft:iron_ingot", 1)
        } else {
            return;
        };

        let stack = ItemStack::new(item_id, count);
        self.give_acting_stack(stack, None, None);
        let short = item_id.trim_start_matches("minecraft:").replace('_', " ");
        self.rpg.push_popup(
            format!("BOTIN {}: {}x {}", rarity, count, short),
            color,
            65,
            guaranteed_boss,
        );
        if guaranteed_boss {
            self.rpg_push_sound("minecraft:entity.player.levelup", 0.9, 1.3);
        }
    }

    /// Executes one of the 4 active class skills (`slot` in 0..4).
    pub(in crate::game) fn rpg_cast_skill(&mut self, slot: usize) {
        if slot >= 4 {
            return;
        }
        let skill = self.rpg.profile.class.skills()[slot];
        if self.rpg.skill_cooldowns[slot] > 0 {
            let secs = (self.rpg.skill_cooldowns[slot] as f32) / 20.0;
            self.rpg.push_popup(
                format!("{} en recarga ({:.1}s)", skill.name, secs),
                [240, 140, 120],
                25,
                false,
            );
            return;
        }
        if self.rpg.mana < skill.mana_cost {
            self.rpg.push_popup(
                format!("Mana insuficiente ({:.0}/{:.0})", self.rpg.mana, skill.mana_cost),
                [108, 168, 255],
                30,
                false,
            );
            self.rpg_push_sound("minecraft:block.note_block.bass", 0.6, 0.7);
            return;
        }
        let Some(p) = self.player.as_ref() else {
            return;
        };
        let origin = [p.position.x, p.position.y + 1.0, p.position.z];
        let feet = [p.position.x, p.position.y, p.position.z];
        let dir = look_dir(self.yaw, self.pitch);

        self.rpg.mana -= skill.mana_cost;
        self.rpg.skill_cooldowns[slot] = skill.cooldown_ticks;
        let power = self.rpg.profile.spell_power();

        match skill.id {
            "whirlwind" => {
                self.rpg_spawn_particles(ParticleType::SweepAttack, origin, [2.2, 0.4, 2.2], 0.0, 14);
                self.rpg_spawn_particles(ParticleType::Crit, origin, [2.0, 0.5, 2.0], 0.15, 18);
                self.rpg_push_sound("minecraft:entity.player.attack.sweep", 1.0, 0.85);
                let hits = self.rpg_aoe_damage(feet, 4.8, 7.5 * power, 0.65, 0.25, 0, false);
                self.rpg.push_popup(
                    format!("TORBELLINO! ({} impactos)", hits),
                    skill.color,
                    40,
                    false,
                );
            }
            "warcry" => {
                self.rpg.warcry_ticks = 160; // 8s
                self.rpg.stamina = (self.rpg.stamina + 35.0).min(self.rpg.profile.max_stamina());
                self.rpg_heal_player(4.0 + power * 1.5);
                self.rpg_spawn_particles(ParticleType::Flame, origin, [1.2, 0.8, 1.2], 0.1, 24);
                self.rpg_push_sound("minecraft:entity.ender_dragon.growl", 0.75, 1.25);
                self.rpg.push_popup("GRITO DE GUERRA! (+35% Dano 8s)", skill.color, 55, false);
            }
            "earthslam" => {
                self.rpg_spawn_particles(ParticleType::Explosion, feet, [2.8, 0.3, 2.8], 0.05, 12);
                self.rpg_spawn_particles(ParticleType::Gust, feet, [2.5, 0.4, 2.5], 0.1, 16);
                self.rpg_push_sound("minecraft:entity.generic.explode", 0.9, 0.8);
                let hits = self.rpg_aoe_damage(feet, 6.2, 10.5 * power, 0.45, 0.85, 0, false);
                self.rpg.push_popup(
                    format!("SALTO SISMICO! ({} lanzados)", hits),
                    skill.color,
                    45,
                    false,
                );
            }
            "titans_wrath" => {
                self.rpg.warcry_ticks = 240; // 12s
                self.rpg_heal_player(8.0 + power * 2.0);
                self.rpg_spawn_particles(ParticleType::Explosion, origin, [4.0, 1.2, 4.0], 0.1, 22);
                self.rpg_spawn_particles(ParticleType::Flame, origin, [3.5, 1.0, 3.5], 0.25, 45);
                self.rpg_push_sound("minecraft:entity.wither.spawn", 0.7, 1.15);
                let hits = self.rpg_aoe_damage(feet, 8.2, 18.0 * power, 1.05, 0.75, 60, false);
                self.rpg.push_popup(
                    format!("IRA DEL TITAN! ({} arrasados)", hits),
                    skill.color,
                    70,
                    true,
                );
            }
            "firebolt" => {
                // Find target point along player's aim (nearest mob in line or 12 blocks ahead).
                let target = self.rpg_ray_target(origin, dir, 18.0);
                self.rpg_spawn_particles(ParticleType::Flame, target, [1.5, 0.9, 1.5], 0.18, 36);
                self.rpg_spawn_particles(ParticleType::Explosion, target, [1.0, 0.6, 1.0], 0.05, 6);
                self.rpg_push_sound("minecraft:entity.blaze.shoot", 1.0, 0.9);
                let hits = self.rpg_aoe_damage(target, 4.6, 9.5 * power, 0.4, 0.3, 100, false);
                self.rpg.push_popup(
                    format!("BOLA DE FUEGO! ({} quemados)", hits),
                    skill.color,
                    40,
                    false,
                );
            }
            "frost_nova" => {
                self.rpg_spawn_particles(ParticleType::Snowflake, origin, [3.4, 0.8, 3.4], 0.1, 48);
                self.rpg_spawn_particles(ParticleType::Freezing, origin, [3.0, 0.8, 3.0], 0.08, 28);
                self.rpg_push_sound("minecraft:block.glass.break", 1.0, 1.45);
                let hits = self.rpg_frost_nova(feet, 6.8, 7.0 * power);
                self.rpg.push_popup(
                    format!("NOVA GLACIAL! ({} congelados)", hits),
                    skill.color,
                    45,
                    false,
                );
            }
            "arcane_lightning" => {
                self.rpg_push_sound("minecraft:entity.lightning_bolt.thunder", 0.75, 1.15);
                let hits = self.rpg_lightning_storm(feet, 11.5, 12.5 * power, 4);
                self.rpg.push_popup(
                    format!("TORMENTA ARCANA! ({} rayos)", hits),
                    skill.color,
                    50,
                    false,
                );
            }
            "meteor_cataclysm" => {
                let target = self.rpg_ray_target(origin, dir, 15.0);
                self.rpg_spawn_particles(ParticleType::Explosion, target, [4.5, 2.0, 4.5], 0.15, 28);
                self.rpg_spawn_particles(ParticleType::SoulFireFlame, target, [4.5, 1.5, 4.5], 0.2, 55);
                self.rpg_spawn_particles(ParticleType::DragonBreath, target, [4.0, 1.2, 4.0], 0.15, 40);
                self.rpg_push_sound("minecraft:entity.generic.explode", 1.0, 0.65);
                let hits = self.rpg_aoe_damage(target, 9.5, 21.0 * power, 0.8, 0.7, 140, false);
                self.rpg.push_popup(
                    format!("CATACLISMO ARCANO! ({} alcanzados)", hits),
                    skill.color,
                    75,
                    true,
                );
            }
            "shadow_strike" => {
                let strike_pt = [
                    origin[0] + dir[0] * 3.0,
                    origin[1] + dir[1] * 1.0,
                    origin[2] + dir[2] * 3.0,
                ];
                self.rpg_spawn_particles(ParticleType::Witch, strike_pt, [1.2, 0.7, 1.2], 0.15, 24);
                self.rpg_spawn_particles(ParticleType::Crit, strike_pt, [1.2, 0.7, 1.2], 0.2, 20);
                self.rpg_push_sound("minecraft:entity.player.attack.crit", 1.0, 1.35);
                let hits = self.rpg_aoe_damage(strike_pt, 3.8, 12.0 * power, 0.35, 0.2, 0, false);
                self.rpg.push_popup(
                    format!("CORTE SOMBRIO! ({} criticos)", hits),
                    skill.color,
                    40,
                    false,
                );
            }
            "phantom_step" => {
                self.rpg.phantom_ticks = 120; // 6s guaranteed crit + speed
                self.rpg.stamina = (self.rpg.stamina + 40.0).min(self.rpg.profile.max_stamina());
                if let Some(p) = self.player.as_mut() {
                    p.health.invulnerable_time = p.health.invulnerable_time.max(24);
                }
                self.rpg_spawn_particles(ParticleType::Portal, origin, [1.0, 1.0, 1.0], 0.3, 35);
                self.rpg_push_sound("minecraft:entity.enderman.teleport", 0.9, 1.25);
                self.rpg.push_popup("PASO FANTASMA! (100% Crit 6s)", skill.color, 55, false);
            }
            "blade_flurry" => {
                let center = [
                    origin[0] + dir[0] * 4.0,
                    origin[1],
                    origin[2] + dir[2] * 4.0,
                ];
                self.rpg_spawn_particles(ParticleType::SweepAttack, center, [2.5, 0.6, 2.5], 0.0, 16);
                self.rpg_spawn_particles(ParticleType::EnchantedHit, center, [2.5, 0.8, 2.5], 0.2, 32);
                self.rpg_push_sound("minecraft:entity.player.attack.sweep", 1.0, 1.5);
                let hits = self.rpg_aoe_damage(center, 5.5, 11.5 * power, 0.25, 0.15, 0, false);
                self.rpg.push_popup(
                    format!("LLUVIA DE DAGAS! ({} cortes)", hits),
                    skill.color,
                    45,
                    false,
                );
            }
            "shadow_dance" => {
                self.rpg.phantom_ticks = 140;
                self.rpg.stamina = self.rpg.profile.max_stamina();
                self.rpg_spawn_particles(ParticleType::Portal, origin, [4.0, 1.2, 4.0], 0.3, 55);
                self.rpg_spawn_particles(ParticleType::Crit, origin, [4.0, 1.0, 4.0], 0.25, 45);
                self.rpg_push_sound("minecraft:entity.enderman.teleport", 1.0, 0.85);
                let hits = self.rpg_aoe_damage(feet, 9.0, 19.5 * power, 0.35, 0.35, 0, false);
                self.rpg.push_popup(
                    format!("DANZA SOMBRIA! ({} ejecutados)", hits),
                    skill.color,
                    70,
                    true,
                );
            }
            "holy_smite" => {
                let target = self.rpg_ray_target(origin, dir, 9.0);
                self.rpg_spawn_particles(ParticleType::EndRod, target, [1.4, 1.4, 1.4], 0.12, 30);
                self.rpg_spawn_particles(ParticleType::Flash, target, [0.2, 0.5, 0.2], 0.0, 2);
                self.rpg_push_sound("minecraft:block.amethyst_block.chime", 1.0, 0.9);
                let hits = self.rpg_aoe_damage(target, 4.4, 9.5 * power, 0.5, 0.3, 40, true);
                self.rpg.push_popup(
                    format!("MARTILLO SAGRADO! ({} purificados)", hits),
                    skill.color,
                    40,
                    false,
                );
            }
            "divine_heal" => {
                let heal = 8.0 + power * 3.5;
                self.rpg_heal_player(heal);
                self.rpg_spawn_particles(ParticleType::Heart, origin, [1.0, 1.0, 1.0], 0.1, 18);
                self.rpg_spawn_particles(ParticleType::EndRod, origin, [1.2, 1.0, 1.2], 0.08, 22);
                self.rpg_push_sound("minecraft:block.beacon.activate", 0.85, 1.35);
                self.rpg.push_popup(
                    format!("LUZ SANADORA! (+{:.1} HP)", heal),
                    skill.color,
                    50,
                    false,
                );
            }
            "consecration" => {
                self.rpg_spawn_particles(ParticleType::EndRod, feet, [3.2, 0.4, 3.2], 0.06, 40);
                self.rpg_spawn_particles(ParticleType::Flame, feet, [3.0, 0.3, 3.0], 0.04, 24);
                self.rpg_push_sound("minecraft:block.bell.use", 0.9, 1.2);
                let hits = self.rpg_aoe_damage(feet, 6.2, 8.5 * power, 0.35, 0.25, 40, true);
                if hits > 0 {
                    self.rpg_heal_player((hits as f32) * 1.8);
                }
                self.rpg.push_popup(
                    format!("CONSAGRACION! ({} tocados)", hits),
                    skill.color,
                    45,
                    false,
                );
            }
            "divine_judgment" => {
                let (_, max_hp) = self.rpg_player_health_pair();
                self.rpg_heal_player(max_hp);
                if let Some(p) = self.player.as_mut() {
                    p.health.invulnerable_time = p.health.invulnerable_time.max(50);
                }
                self.rpg_spawn_particles(ParticleType::TotemOfUndying, origin, [3.5, 1.5, 3.5], 0.25, 50);
                self.rpg_push_sound("minecraft:ui.toast.challenge_complete", 1.0, 1.05);
                let hits = self.rpg_lightning_storm(feet, 9.5, 18.0 * power, 6);
                self.rpg.push_popup(
                    format!("JUICIO DIVINO! ({} juzgados)", hits),
                    skill.color,
                    75,
                    true,
                );
            }
            _ => {}
        }

        if self.rpg.profile.active_quest.kind == QuestKind::CastSkills {
            self.rpg_advance_quest(origin);
        }
    }

    fn rpg_ray_target(&self, origin: [f64; 3], dir: [f64; 3], max_dist: f64) -> [f64; 3] {
        // Prefer nearest alive mob close to the aim ray.
        let mut best: Option<(f64, [f64; 3])> = None;
        for mob in &self.mobs {
            if !mob.alive() || mob.removed {
                continue;
            }
            let to = [
                mob.position.x - origin[0],
                mob.position.y + f64::from(mob.kind.height) * 0.5 - origin[1],
                mob.position.z - origin[2],
            ];
            let proj = to[0] * dir[0] + to[1] * dir[1] + to[2] * dir[2];
            if proj <= 0.5 || proj > max_dist {
                continue;
            }
            let perp_sq = (to[0] - dir[0] * proj).powi(2)
                + (to[1] - dir[1] * proj).powi(2)
                + (to[2] - dir[2] * proj).powi(2);
            if perp_sq < 5.0 && best.is_none_or(|(d, _)| proj < d) {
                best = Some((proj, [mob.position.x, mob.position.y + 0.8, mob.position.z]));
            }
        }
        if let Some((_, at)) = best {
            return at;
        }
        [
            origin[0] + dir[0] * (max_dist * 0.55),
            (origin[1] + dir[1] * (max_dist * 0.55)).max(origin[1] - 2.0),
            origin[2] + dir[2] * (max_dist * 0.55),
        ]
    }

    fn rpg_aoe_damage(
        &mut self,
        center: [f64; 3],
        radius: f64,
        base_damage: f32,
        knockback_xz: f64,
        knockback_y: f64,
        fire_ticks: i32,
        double_undead: bool,
    ) -> usize {
        let r2 = radius * radius;
        let targets: Vec<(usize, u32, String, [f64; 3])> = self
            .mobs
            .iter()
            .enumerate()
            .filter(|(_, m)| m.alive() && !m.removed)
            .filter_map(|(idx, m)| {
                let dx = m.position.x - center[0];
                let dy = m.position.y - center[1];
                let dz = m.position.z - center[2];
                if dx * dx + dy * dy + dz * dz <= r2 {
                    Some((
                        idx,
                        m.id,
                        m.kind.id.clone(),
                        [m.position.x, m.position.y, m.position.z],
                    ))
                } else {
                    None
                }
            })
            .collect();

        let from = self
            .player
            .as_ref()
            .map(|p| [p.position.x, p.position.y, p.position.z]);
        let mut hit_count = 0;
        for (idx, mob_id, kind, at) in targets {
            if idx >= self.mobs.len() || self.mobs[idx].id != mob_id || !self.mobs[idx].alive() {
                continue;
            }
            let dmg = if double_undead && is_undead_only(&kind) {
                base_damage * 2.0
            } else {
                base_damage
            };
            let source = match from {
                Some(f) => self.attack_source(f),
                None => Damage::of(DamageKind::Generic),
            };
            let old_hp = self.mobs[idx].health;
            let landed = self.hurt_by_player(idx, dmg, source);
            if landed {
                hit_count += 1;
                let dx = at[0] - center[0];
                let dz = at[2] - center[2];
                let len = (dx * dx + dz * dz).sqrt().max(0.001);
                let mob = &mut self.mobs[idx];
                mob.velocity.x += (dx / len) * knockback_xz;
                mob.velocity.y = mob.velocity.y.max(knockback_y);
                mob.velocity.z += (dz / len) * knockback_xz;
                if fire_ticks > 0 {
                    mob.fire_ticks = mob.fire_ticks.max(fire_ticks);
                }
                mob.needs_sync = true;
                if old_hp > 0.0 && !mob.alive() {
                    self.native_kill_event(idx);
                    self.rpg_on_mob_killed(mob_id, &kind, at);
                }
            }
        }
        hit_count
    }

    fn rpg_frost_nova(&mut self, center: [f64; 3], radius: f64, damage: f32) -> usize {
        let r2 = radius * radius;
        let targets: Vec<(usize, u32, String, [f64; 3])> = self
            .mobs
            .iter()
            .enumerate()
            .filter(|(_, m)| m.alive() && !m.removed)
            .filter_map(|(idx, m)| {
                let dx = m.position.x - center[0];
                let dy = m.position.y - center[1];
                let dz = m.position.z - center[2];
                if dx * dx + dy * dy + dz * dz <= r2 {
                    Some((
                        idx,
                        m.id,
                        m.kind.id.clone(),
                        [m.position.x, m.position.y, m.position.z],
                    ))
                } else {
                    None
                }
            })
            .collect();

        let from = self
            .player
            .as_ref()
            .map(|p| [p.position.x, p.position.y, p.position.z]);
        let mut hits = 0;
        for (idx, mob_id, kind, at) in targets {
            if idx >= self.mobs.len() || self.mobs[idx].id != mob_id || !self.mobs[idx].alive() {
                continue;
            }
            let source = match from {
                Some(f) => self.attack_source(f),
                None => Damage::of(DamageKind::Freeze),
            };
            let old_hp = self.mobs[idx].health;
            if self.hurt_by_player(idx, damage, source) {
                hits += 1;
                let mob = &mut self.mobs[idx];
                mob.velocity = Vec3::ZERO;
                mob.stuck_multiplier = Vec3::new(0.25, 0.4, 0.25);
                mob.needs_sync = true;
                if old_hp > 0.0 && !mob.alive() {
                    self.native_kill_event(idx);
                    self.rpg_on_mob_killed(mob_id, &kind, at);
                }
            }
        }
        hits
    }

    fn rpg_lightning_storm(
        &mut self,
        center: [f64; 3],
        radius: f64,
        damage: f32,
        max_targets: usize,
    ) -> usize {
        let r2 = radius * radius;
        let mut targets: Vec<(f64, usize, u32, String, [f64; 3])> = self
            .mobs
            .iter()
            .enumerate()
            .filter(|(_, m)| m.alive() && !m.removed)
            .filter_map(|(idx, m)| {
                let dx = m.position.x - center[0];
                let dy = m.position.y - center[1];
                let dz = m.position.z - center[2];
                let d2 = dx * dx + dy * dy + dz * dz;
                (d2 <= r2).then(|| {
                    (
                        d2,
                        idx,
                        m.id,
                        m.kind.id.clone(),
                        [m.position.x, m.position.y, m.position.z],
                    )
                })
            })
            .collect();
        targets.sort_by(|a, b| a.0.total_cmp(&b.0));
        targets.truncate(max_targets);

        let from = self
            .player
            .as_ref()
            .map(|p| [p.position.x, p.position.y, p.position.z]);
        let mut hits = 0;
        for (_, idx, mob_id, kind, at) in targets {
            if idx >= self.mobs.len() || self.mobs[idx].id != mob_id || !self.mobs[idx].alive() {
                continue;
            }
            self.spawn_bolt(at, true);
            self.rpg_spawn_particles(ParticleType::ElectricSpark, at, [0.8, 1.4, 0.8], 0.2, 24);
            let source = match from {
                Some(f) => self.attack_source(f),
                None => Damage::of(DamageKind::LightningBolt),
            };
            let old_hp = self.mobs[idx].health;
            if self.hurt_by_player(idx, damage, source) {
                hits += 1;
                if old_hp > 0.0 && !self.mobs[idx].alive() {
                    self.native_kill_event(idx);
                    self.rpg_on_mob_killed(mob_id, &kind, at);
                }
            }
        }
        hits
    }

    /// Summons a scaled RPG Elite Boss ahead of the player with boss bar & guaranteed Epic/Legendary loot!
    pub(in crate::game) fn rpg_summon_boss(&mut self, tier_override: Option<u32>) {
        let Some(p) = self.player.as_ref() else {
            return;
        };
        let dir = look_dir(self.yaw, 0.0);
        let pos = [
            p.position.x + dir[0] * 6.5,
            p.position.y + 0.5,
            p.position.z + dir[2] * 6.5,
        ];
        let level = tier_override.unwrap_or(self.rpg.profile.level).max(1);
        let (mob_type, boss_name) = match (level + self.rpg.profile.bosses_slain) % 4 {
            0 => ("wither_skeleton", "Senor Esqueleto Oscuro"),
            1 => ("vindicator", "Campeon de la Horda"),
            2 => ("blaze", "Archidemonio Igneo"),
            _ => ("zombie", "Titan No-Muerto"),
        };
        let Some(id) = self.spawn_mob_facing(
            mob_type,
            pos,
            false,
            super::super::creatures::SpawnSite::Finalizing(
                horizon_client::mobs::spawn_rules::Reason::Command,
            ),
            (self.yaw + 180.0) % 360.0,
        ) else {
            self.rpg_send_chat("[RPG] No se pudo invocar el Jefe (comprueba que la dificultad no sea Pacifica).");
            return;
        };

        let max_hp = 60.0 + (level as f32) * 28.0;
        let display = format!("[JEFE LV.{}] {}", level, boss_name);
        if let Some(mob) = self.mobs.iter_mut().find(|m| m.id == id) {
            mob.attrs.max_health = max_hp;
            mob.health = max_hp;
            mob.attrs.attack_damage = (mob.attrs.attack_damage + (level as f32) * 1.2).min(24.0);
            mob.attrs.knockback_resistance = 0.65;
            mob.persistent = true;
            mob.custom_name = Some(display.clone());
            mob.custom_name_text = Some(Text::from(display.as_str()));
            mob.name_visible = true;
            mob.needs_sync = true;
        }
        self.rpg.active_boss = Some(RpgBossHud {
            entity_id: id,
            name: boss_name.to_owned(),
            level,
            health: max_hp,
            max_health: max_hp,
        });
        self.spawn_bolt(pos, true);
        self.rpg_spawn_particles(ParticleType::SoulFireFlame, pos, [1.5, 2.0, 1.5], 0.15, 45);
        self.rpg_push_sound("minecraft:entity.wither.spawn", 0.85, 0.9);
        self.rpg.push_popup(
            format!("JEFE INVOCADO: {} (LV.{})", boss_name, level),
            [255, 86, 86],
            90,
            true,
        );
        self.rpg_send_chat(&format!(
            "[RPG] Ha aparecido {} (Nivel {}, {:.0} HP)! Derrotalo para Botin Epico/Legendario.",
            boss_name, level, max_hp
        ));
    }
}
