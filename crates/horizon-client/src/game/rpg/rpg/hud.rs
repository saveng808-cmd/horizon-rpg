//! Client-side RPG input (Dodge Roll, Skills, Character Menu) and minimalist Survival RPG HUD.
use super::super::{Game, Screen};
use super::classes::RpgClass;
use super::state::{RpgAction, RpgHudSnapshot, RpgStat};
use horizon_client::hud::{HudAtlas, HudBatch, rgba};
use horizon_core::geometry::trig;
use winit::keyboard::KeyCode;

fn draw_panel(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    bg: u32,
    edge: u32,
) {
    batch.fill(atlas, x, y, w, h, bg);
    batch.fill(atlas, x, y, w, 1.0, edge);
    batch.fill(atlas, x, y + h - 1.0, w, 1.0, edge);
}

fn draw_thin_bar(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fraction: f32,
    fill_top: u32,
    fill_bot: u32,
) {
    let frac = fraction.clamp(0.0, 1.0);
    batch.fill(atlas, x, y, w, h, rgba(8, 10, 16, 155));
    let inner_w = w * frac;
    if inner_w > 0.5 {
        batch.fill_gradient(atlas, (x, y, inner_w, h), fill_top, fill_bot);
        if h >= 3.0 {
            batch.fill(atlas, x, y, inner_w, 1.0, rgba(255, 255, 255, 45));
        }
    }
    batch.fill(atlas, x, y + h, w, 1.0, rgba(0, 0, 0, 120));
}

impl Game<'_> {
    fn rpg_send_action(&mut self, action: RpgAction) {
        if let Some(integrated) = self.integrated.as_ref() {
            if let Ok(mut bridge) = integrated.rpg_bridge().lock() {
                bridge.pending_actions.push_back(action);
            }
        } else {
            match action {
                RpgAction::CastSkill(slot) => self.rpg_cast_skill(slot),
                RpgAction::Dodge => self.rpg_apply_dodge_server(),
                RpgAction::SpendStat(stat, n) => {
                    self.rpg.profile.spend_stat(stat, n);
                    self.rpg_sync_player_attributes();
                }
                RpgAction::SetClass(c) => self.rpg_set_class(c),
                RpgAction::SummonBoss(t) => self.rpg_summon_boss(t),
                RpgAction::HealFull => self.rpg_heal_full(),
            }
        }
    }

    fn rpg_snapshot(&self) -> Option<RpgHudSnapshot> {
        if let Some(integrated) = self.integrated.as_ref() {
            let guard = integrated.rpg_bridge().lock().ok()?;
            if guard.snapshot.active {
                return Some(guard.snapshot.clone());
            }
        }
        if self.player.is_some() && self.rpg.loaded {
            let (hp, max_hp) = self.rpg_player_health_pair();
            return Some(self.rpg.build_snapshot(hp, max_hp));
        }
        None
    }

    /// Plays any sound cues queued by the server RPG engine on the client's real audio mixer.
    pub(in crate::game) fn drain_rpg_client_effects(&mut self) {
        self.rpg.client_dodge_cd = self.rpg.client_dodge_cd.saturating_sub(1);
        let cues = self
            .integrated
            .as_ref()
            .and_then(|i| i.rpg_bridge().lock().ok())
            .map(|mut b| b.pending_sounds.drain(..).collect::<Vec<_>>())
            .unwrap_or_default();
        if cues.is_empty() {
            return;
        }
        let pos = self
            .player
            .as_ref()
            .map(|p| [p.position.x, p.position.y, p.position.z]);
        for cue in cues {
            self.audio.play(&cue.sound, pos, cue.volume, cue.pitch);
        }
    }

    /// Handles RPG hotkeys while in `Screen::Playing`. Returns `true` if the key was consumed.
    pub(in crate::game) fn handle_rpg_key_press(&mut self, key: KeyCode) -> bool {
        if self.screen != Screen::Playing || self.spectator() || self.player.is_none() {
            return false;
        }

        if key == KeyCode::KeyK {
            self.rpg.menu_open = !self.rpg.menu_open;
            let pos = self
                .player
                .as_ref()
                .map(|p| [p.position.x, p.position.y, p.position.z]);
            self.audio.play("minecraft:ui.button.click", pos, 0.6, 1.15);
            return true;
        }

        if self.rpg.menu_open {
            match key {
                KeyCode::Escape => {
                    self.rpg.menu_open = false;
                    return true;
                }
                KeyCode::Digit1 => {
                    self.rpg_send_action(RpgAction::SpendStat(RpgStat::Str, 1));
                    return true;
                }
                KeyCode::Digit2 => {
                    self.rpg_send_action(RpgAction::SpendStat(RpgStat::Dex, 1));
                    return true;
                }
                KeyCode::Digit3 => {
                    self.rpg_send_action(RpgAction::SpendStat(RpgStat::Int, 1));
                    return true;
                }
                KeyCode::Digit4 => {
                    self.rpg_send_action(RpgAction::SpendStat(RpgStat::Vit, 1));
                    return true;
                }
                KeyCode::Digit5 => {
                    self.rpg_send_action(RpgAction::SpendStat(RpgStat::Lck, 1));
                    return true;
                }
                KeyCode::F6 => {
                    self.rpg_send_action(RpgAction::SetClass(RpgClass::Warrior));
                    return true;
                }
                KeyCode::F7 => {
                    self.rpg_send_action(RpgAction::SetClass(RpgClass::Mage));
                    return true;
                }
                KeyCode::F8 => {
                    self.rpg_send_action(RpgAction::SetClass(RpgClass::Rogue));
                    return true;
                }
                KeyCode::F9 => {
                    self.rpg_send_action(RpgAction::SetClass(RpgClass::Paladin));
                    return true;
                }
                KeyCode::KeyB => {
                    self.rpg.menu_open = false;
                    self.rpg_send_action(RpgAction::SummonBoss(None));
                    return true;
                }
                KeyCode::KeyH => {
                    self.rpg_send_action(RpgAction::HealFull);
                    return true;
                }
                _ => {}
            }
        }

        match key {
            KeyCode::KeyR => {
                self.rpg_client_dodge_roll();
                true
            }
            KeyCode::KeyZ => {
                self.rpg_send_action(RpgAction::CastSkill(0));
                true
            }
            KeyCode::KeyX => {
                self.rpg_send_action(RpgAction::CastSkill(1));
                true
            }
            KeyCode::KeyC => {
                self.rpg_send_action(RpgAction::CastSkill(2));
                true
            }
            KeyCode::KeyV => {
                self.rpg_send_action(RpgAction::CastSkill(3));
                true
            }
            _ => false,
        }
    }

    fn rpg_client_dodge_roll(&mut self) {
        let Some(snap) = self.rpg_snapshot() else {
            return;
        };
        let cost = snap.class.dodge_stamina_cost();
        if self.rpg.client_dodge_cd > 0 || snap.dodge_cooldown > 0 || snap.stamina < cost {
            return;
        }
        self.rpg.client_dodge_cd = snap.class.dodge_cooldown_ticks();

        let yaw = f64::from(self.yaw * trig::DEG_TO_RAD);
        let fwd_x = -f64::from(trig::sin(yaw));
        let fwd_z = f64::from(trig::cos(yaw));
        let right_x = -fwd_z;
        let right_z = fwd_x;

        let forward = i32::from(self.keys.held(horizon_client::actions::Action::Forward))
            - i32::from(self.keys.held(horizon_client::actions::Action::Back));
        let strafe = i32::from(self.keys.held(horizon_client::actions::Action::Right))
            - i32::from(self.keys.held(horizon_client::actions::Action::Left));

        let (mut dx, mut dz) = if forward != 0 || strafe != 0 {
            (
                fwd_x * f64::from(forward) + right_x * f64::from(strafe),
                fwd_z * f64::from(forward) + right_z * f64::from(strafe),
            )
        } else {
            (fwd_x, fwd_z)
        };
        let len = (dx * dx + dz * dz).sqrt().max(0.001);
        dx /= len;
        dz /= len;

        let dash_speed = if snap.class == RpgClass::Rogue { 1.15 } else { 0.92 };
        if let Some(p) = self.player.as_mut() {
            p.velocity.x = dx * dash_speed;
            p.velocity.z = dz * dash_speed;
            if p.ground.on_ground {
                p.velocity.y = 0.24;
            }
        }
        self.rpg_send_action(RpgAction::Dodge);
    }

    /// Minimalist Valheim / Elden-Ring-inspired Survival RPG HUD.
    pub(in crate::game) fn draw_rpg_hud(&mut self, batch: &mut HudBatch) {
        self.drain_rpg_client_effects();
        if self.screen != Screen::Playing || self.ui.hide_gui || self.player.is_none() {
            return;
        }
        let Some(snap) = self.rpg_snapshot() else {
            return;
        };
        let atlas = &self.gui.atlas;
        let w = batch.width;
        let h = batch.height;
        let [ar, ag, ab] = snap.class.accent_rgb();
        let accent = rgba(ar, ag, ab, 235);

        // ============================================================
        // 1. TOP-LEFT: Clean frameless bars (no heavy box border)
        // ============================================================
        let x = 10.0;
        let mut y = 10.0;
        let bar_w = (w * 0.20).clamp(88.0, 128.0);

        // Subtle left accent line beside the status cluster
        batch.fill(atlas, x - 4.0, y, 2.0, 34.0, rgba(ar, ag, ab, 185));

        let header = format!("Nv.{} {}", snap.level, snap.class.display_name());
        batch.text(atlas, &header, x, y - 1.0, rgba(242, 240, 234, 245), true);

        let gold_str = format!("{}g", snap.gold);
        let gw = HudBatch::text_width(atlas, &gold_str);
        batch.text(
            atlas,
            &gold_str,
            x + bar_w - gw,
            y - 1.0,
            rgba(232, 192, 92, 240),
            true,
        );
        y += 11.0;

        // HP bar (thin crimson)
        draw_thin_bar(
            batch,
            atlas,
            x,
            y,
            bar_w,
            5.0,
            snap.health / snap.max_health.max(1.0),
            rgba(206, 56, 62, 235),
            rgba(138, 28, 34, 235),
        );
        let hp_num = format!("{:.0}/{:.0}", snap.health, snap.max_health);
        batch.text(atlas, &hp_num, x + bar_w + 5.0, y - 2.0, rgba(235, 195, 195, 220), true);
        y += 8.0;

        // MP bar (muted arcane blue)
        draw_thin_bar(
            batch,
            atlas,
            x,
            y,
            bar_w * 0.92,
            4.0,
            snap.mana / snap.max_mana.max(1.0),
            rgba(74, 138, 212, 230),
            rgba(38, 76, 146, 230),
        );
        y += 7.0;

        // Stamina bar (muted sage green)
        draw_thin_bar(
            batch,
            atlas,
            x,
            y,
            bar_w * 0.84,
            3.0,
            snap.stamina / snap.max_stamina.max(1.0),
            rgba(92, 186, 122, 225),
            rgba(48, 118, 72, 225),
        );
        y += 6.0;

        // XP line (razor-thin amber)
        let xp_frac = (snap.xp as f32) / (snap.xp_next.max(1) as f32);
        draw_thin_bar(
            batch,
            atlas,
            x,
            y,
            bar_w,
            2.0,
            xp_frac,
            rgba(228, 178, 72, 225),
            rgba(176, 122, 34, 225),
        );
        y += 8.0;

        // Minimal inline indicators only when active
        if snap.stat_points > 0 {
            let txt = format!("+{} pts [K]", snap.stat_points);
            batch.fill(atlas, x - 2.0, y - 1.0, HudBatch::text_width(atlas, &txt) + 6.0, 10.0, rgba(16, 24, 18, 165));
            batch.text(atlas, &txt, x + 1.0, y, rgba(138, 232, 162, 245), true);
            y += 12.0;
        }
        if snap.warcry_ticks > 0 {
            let txt = format!("FURIA {:.0}s", snap.warcry_ticks as f32 / 20.0);
            batch.text(atlas, &txt, x, y, rgba(242, 168, 92, 240), true);
            y += 10.0;
        }
        if snap.phantom_ticks > 0 {
            let txt = format!("CRIT {:.0}s", snap.phantom_ticks as f32 / 20.0);
            batch.text(atlas, &txt, x, y, rgba(196, 146, 240, 240), true);
        }

        // ============================================================
        // 2. TOP-CENTER: Boss Bar (clean Elden Ring style)
        // ============================================================
        if let Some(boss) = &snap.active_boss {
            let bw = (w * 0.42).clamp(140.0, 260.0);
            let bx = (w - bw) * 0.5;
            let by = 14.0;
            let btitle = format!("{}  ·  Nv.{}", boss.name, boss.level);
            let btw = HudBatch::text_width(atlas, &btitle);
            batch.text(
                atlas,
                &btitle,
                bx + (bw - btw) * 0.5,
                by - 9.0,
                rgba(242, 224, 188, 245),
                true,
            );
            draw_thin_bar(
                batch,
                atlas,
                bx,
                by + 1.0,
                bw,
                6.0,
                boss.health / boss.max_health.max(1.0),
                rgba(196, 38, 46, 245),
                rgba(112, 16, 22, 245),
            );
        }

        // ============================================================
        // 3. TOP-RIGHT: Frameless Quest Text (no bulky yellow box)
        // ============================================================
        let qx_right = w - 10.0;
        let qy = 10.0;
        let qtitle = &snap.quest.title;
        let qtw = HudBatch::text_width(atlas, qtitle);
        batch.text(
            atlas,
            qtitle,
            qx_right - qtw,
            qy,
            rgba(236, 200, 108, 240),
            true,
        );
        let qobj = format!("{} ({}/{})", snap.quest.objective, snap.quest.progress, snap.quest.target);
        let qow = HudBatch::text_width(atlas, &qobj);
        batch.text(
            atlas,
            &qobj,
            qx_right - qow,
            qy + 10.0,
            rgba(218, 222, 228, 220),
            true,
        );
        let q_frac = (snap.quest.progress as f32) / (snap.quest.target.max(1) as f32);
        let qbw = qow.max(qtw).clamp(70.0, 130.0);
        draw_thin_bar(
            batch,
            atlas,
            qx_right - qbw,
            qy + 21.0,
            qbw,
            2.0,
            q_frac,
            rgba(232, 184, 72, 235),
            rgba(168, 120, 32, 235),
        );

        if snap.combo >= 2 {
            let ctxt = format!("×{} COMBO", snap.combo);
            let cw = HudBatch::text_width(atlas, &ctxt);
            batch.text(
                atlas,
                &ctxt,
                qx_right - cw,
                qy + 28.0,
                rgba(248, 198, 92, 245),
                true,
            );
        }

        // ============================================================
        // 4. BOTTOM-RIGHT: Compact Translucent Skill Strip (never clips)
        // ============================================================
        let skills = snap.class.skills();
        let slot_w = 26.0;
        let slot_h = 22.0;
        let gap = 3.0;
        let total_w = 5.0 * slot_w + 4.0 * gap;
        let sx0 = (w - total_w - 8.0).max(w * 0.5 + 94.0);
        let sy0 = h - slot_h - 6.0;

        for (i, skill) in skills.iter().enumerate() {
            let sx = sx0 + (i as f32) * (slot_w + gap);
            let cd = snap.skill_cooldowns[i];
            let max_cd = snap.skill_max_cooldowns[i].max(1);
            let ready = cd == 0 && snap.mana >= skill.mana_cost;
            let [sr, sg, sb] = skill.color;

            batch.fill(atlas, sx, sy0, slot_w, slot_h, rgba(10, 12, 18, 175));
            batch.fill(
                atlas,
                sx,
                sy0 + slot_h - 2.0,
                slot_w,
                2.0,
                if ready {
                    rgba(sr, sg, sb, 225)
                } else {
                    rgba(64, 68, 78, 140)
                },
            );

            batch.text(
                atlas,
                skill.key,
                sx + 3.0,
                sy0 + 2.0,
                if ready {
                    rgba(245, 240, 220, 245)
                } else {
                    rgba(140, 144, 155, 195)
                },
                true,
            );

            if cd > 0 {
                let frac = (cd as f32) / (max_cd as f32);
                let ch = (slot_h - 2.0) * frac.clamp(0.0, 1.0);
                batch.fill(atlas, sx, sy0 + slot_h - 2.0 - ch, slot_w, ch, rgba(0, 0, 0, 150));
                let cd_txt = format!("{:.0}", (cd as f32 / 20.0).ceil());
                let cw = HudBatch::text_width(atlas, &cd_txt);
                batch.text(atlas, &cd_txt, sx + (slot_w - cw) * 0.5, sy0 + 10.0, rgba(242, 156, 132, 245), true);
            } else {
                let nw = HudBatch::text_width(atlas, skill.short_name);
                batch.text(
                    atlas,
                    skill.short_name,
                    sx + (slot_w - nw) * 0.5,
                    sy0 + 11.0,
                    if ready {
                        rgba(220, 226, 236, 235)
                    } else {
                        rgba(130, 134, 145, 185)
                    },
                    true,
                );
            }
        }

        // Dodge [R]
        let rx = sx0 + 4.0 * (slot_w + gap);
        let dodge_ready = snap.dodge_cooldown == 0 && snap.stamina >= snap.class.dodge_stamina_cost();
        batch.fill(atlas, rx, sy0, slot_w, slot_h, rgba(10, 12, 18, 175));
        batch.fill(
            atlas,
            rx,
            sy0 + slot_h - 2.0,
            slot_w,
            2.0,
            if dodge_ready {
                rgba(104, 212, 148, 225)
            } else {
                rgba(64, 68, 78, 140)
            },
        );
        batch.text(atlas, "R", rx + 3.0, sy0 + 2.0, rgba(186, 240, 204, 240), true);
        let dw = HudBatch::text_width(atlas, "Roll");
        batch.text(
            atlas,
            "Roll",
            rx + (slot_w - dw) * 0.5,
            sy0 + 11.0,
            if dodge_ready {
                rgba(220, 238, 228, 235)
            } else {
                rgba(130, 134, 145, 185)
            },
            true,
        );

        // ============================================================
        // 5. Floating combat text (clean, no noisy boxes)
        // ============================================================
        let mut float_y = h * 0.34;
        for popup in snap.popups.iter().rev() {
            let alpha = ((popup.ticks_left as f32 / popup.max_ticks.max(1) as f32) * 2.2)
                .clamp(0.0, 1.0);
            let a = (alpha * 255.0) as u8;
            let [pr, pg, pb] = popup.color;
            let tw = HudBatch::text_width(atlas, &popup.text);
            let px = (w - tw) * 0.5;
            if popup.banner {
                let by = h * 0.22;
                batch.fill(atlas, px - 8.0, by - 2.0, tw + 16.0, 13.0, rgba(10, 12, 18, (alpha * 170.0) as u8));
                batch.text(atlas, &popup.text, px, by + 1.0, rgba(pr, pg, pb, a), true);
            } else {
                batch.text(atlas, &popup.text, px, float_y, rgba(pr, pg, pb, a), true);
                float_y -= 11.0;
            }
        }

        // ============================================================
        // 6. Character Sheet Overlay (`K`)
        // ============================================================
        if self.rpg.menu_open {
            self.draw_rpg_character_panel(batch, &snap, accent);
        }
    }

    fn draw_rpg_character_panel(&self, batch: &mut HudBatch, snap: &RpgHudSnapshot, accent: u32) {
        let atlas = &self.gui.atlas;
        let w = batch.width;
        let h = batch.height;
        let pw = 276.0;
        let ph = 172.0;
        let x = ((w - pw) * 0.5).floor();
        let y = ((h - ph) * 0.5).floor();

        draw_panel(
            batch,
            atlas,
            x,
            y,
            pw,
            ph,
            rgba(12, 14, 22, 232),
            accent,
        );

        let title = format!("{}  ·  Nv.{}", snap.class.display_name(), snap.level);
        batch.text(atlas, &title, x + 10.0, y + 7.0, rgba(242, 228, 184, 255), true);

        let close_hint = "K / ESC";
        let cw = HudBatch::text_width(atlas, close_hint);
        batch.text(atlas, close_hint, x + pw - cw - 10.0, y + 7.0, rgba(170, 176, 190, 215), true);

        let passive = snap.class.passive_desc();
        batch.text(atlas, passive, x + 10.0, y + 22.0, rgba(186, 206, 228, 230), true);

        let lx = x + 10.0;
        let mut ly = y + 38.0;
        let pts_hdr = format!("Atributos  ·  {} puntos libres", snap.stat_points);
        batch.text(
            atlas,
            &pts_hdr,
            lx,
            ly,
            if snap.stat_points > 0 {
                rgba(138, 232, 162, 250)
            } else {
                rgba(206, 212, 224, 225)
            },
            true,
        );
        ly += 12.0;

        let rows = [
            ("[1] STR", snap.str_stat, "+6% dano fisico"),
            ("[2] DEX", snap.dex_stat, "+1.5% crit / stamina"),
            ("[3] INT", snap.int_stat, "+8 mana / hechizos"),
            ("[4] VIT", snap.vit_stat, "+1 HP max"),
            ("[5] LCK", snap.lck_stat, "+8% oro / botin"),
        ];
        for (name, val, bonus) in rows {
            let line = format!("{}:  {}   ({})", name, val, bonus);
            batch.text(atlas, &line, lx, ly, rgba(232, 236, 244, 240), true);
            ly += 11.0;
        }

        ly += 4.0;
        let summary = format!("Oro: {}g  ·  Bajas: {}  ·  Jefes: {}", snap.gold, snap.total_kills, snap.bosses_slain);
        batch.text(atlas, &summary, lx, ly, rgba(232, 192, 92, 240), true);

        let by = y + ph - 36.0;
        batch.fill(atlas, x + 8.0, by - 4.0, pw - 16.0, 1.0, rgba(255, 255, 255, 32));
        batch.text(
            atlas,
            "Clases: [F6] Guerrero  [F7] Mago  [F8] Picaro  [F9] Paladin",
            x + 10.0,
            by + 2.0,
            rgba(210, 218, 234, 235),
            true,
        );
        batch.text(
            atlas,
            "[B] Jefe RPG   ·   [H] Curar   ·   [Z/X/C/V] Skills   ·   [R] Roll",
            x + 10.0,
            by + 15.0,
            rgba(228, 178, 118, 235),
            true,
        );
    }
}
