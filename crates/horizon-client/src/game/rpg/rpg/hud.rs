//! Client-side RPG input (Dodge Roll, Skills, Character Menu) and Hytale-style HUD renderer.
use super::super::{Game, Screen};
use super::classes::RpgClass;
use super::state::{RpgAction, RpgHudSnapshot, RpgStat};
use horizon_client::hud::{HudAtlas, HudBatch, rgba};
use horizon_core::geometry::trig;
use winit::keyboard::KeyCode;

fn fill_framed_box(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    bg_top: u32,
    bg_bot: u32,
    border: u32,
) {
    batch.fill_gradient(atlas, (x, y, w, h), bg_top, bg_bot);
    batch.fill(atlas, x, y, w, 1.0, border);
    batch.fill(atlas, x, y + h - 1.0, w, 1.0, border);
    batch.fill(atlas, x, y, 1.0, h, border);
    batch.fill(atlas, x + w - 1.0, y, 1.0, h, border);
}

fn draw_bar(
    batch: &mut HudBatch,
    atlas: &HudAtlas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    fraction: f32,
    top_col: u32,
    bot_col: u32,
    label: &str,
) {
    let frac = fraction.clamp(0.0, 1.0);
    batch.fill(atlas, x, y, w, h, rgba(14, 16, 24, 215));
    let inner_w = (w - 2.0) * frac;
    if inner_w > 0.5 {
        batch.fill_gradient(atlas, (x + 1.0, y + 1.0, inner_w, h - 2.0), top_col, bot_col);
    }
    batch.fill(atlas, x, y, w, 1.0, rgba(255, 255, 255, 42));
    batch.fill(atlas, x, y + h - 1.0, w, 1.0, rgba(0, 0, 0, 180));
    if !label.is_empty() {
        let tw = HudBatch::text_width(atlas, label);
        batch.text(
            atlas,
            label,
            x + (w - tw) * 0.5,
            y + (h - 8.0) * 0.5,
            rgba(255, 255, 255, 245),
            true,
        );
    }
}

impl Game<'_> {
    fn rpg_send_action(&mut self, action: RpgAction) {
        if let Some(integrated) = self.integrated.as_ref() {
            if let Ok(mut bridge) = integrated.rpg_bridge().lock() {
                bridge.pending_actions.push_back(action);
            }
        } else {
            // Standalone/local fallback when no integrated server is active.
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

        // Toggle RPG Character / Class / Stats Sheet with `K`.
        if key == KeyCode::KeyK {
            self.rpg.menu_open = !self.rpg.menu_open;
            let pos = self
                .player
                .as_ref()
                .map(|p| [p.position.x, p.position.y, p.position.z]);
            self.audio.play("minecraft:ui.button.click", pos, 0.6, 1.15);
            return true;
        }

        // While the RPG Character Panel is open, allow quick stat allocation, class switch, and boss summon!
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

        // Action Combat Hotkeys:
        // [R] Dodge Roll | [Z] Skill 1 | [X] Skill 2 | [C] Skill 3 | [V] Ultimate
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

    /// Instant client-side Dodge Roll physics impulse + server i-frames & stamina sync!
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

    /// Draws the complete Hytale-style RPG HUD overlay over the world.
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
        let accent = rgba(ar, ag, ab, 240);
        let dark_top = rgba(16, 18, 28, 212);
        let dark_bot = rgba(10, 11, 18, 224);

        // ============================================================
        // 1. TOP-LEFT: Hytale-style Character Frame (Class, Level, HP/MP/STA/XP)
        // ============================================================
        let fx = 8.0;
        let fy = 8.0;
        let fw = 152.0;
        let fh = 66.0;
        fill_framed_box(batch, atlas, fx, fy, fw, fh, dark_top, dark_bot, accent);
        // Accent left ribbon
        batch.fill(atlas, fx + 1.0, fy + 1.0, 3.0, fh - 2.0, accent);

        let header = format!("LV.{} {}", snap.level, snap.class.display_name());
        batch.text(atlas, &header, fx + 8.0, fy + 5.0, accent, true);

        let gold_str = format!("{}g", snap.gold);
        let gw = HudBatch::text_width(atlas, &gold_str);
        batch.text(
            atlas,
            &gold_str,
            fx + fw - gw - 6.0,
            fy + 5.0,
            rgba(255, 215, 86, 255),
            true,
        );

        // Health bar
        let hp_label = format!("HP {:.0}/{:.0}", snap.health, snap.max_health);
        draw_bar(
            batch,
            atlas,
            fx + 8.0,
            fy + 16.0,
            fw - 14.0,
            10.0,
            snap.health / snap.max_health.max(1.0),
            rgba(235, 68, 78, 245),
            rgba(168, 28, 42, 245),
            &hp_label,
        );

        // Mana bar
        let mp_label = format!("MP {:.0}/{:.0}", snap.mana, snap.max_mana);
        draw_bar(
            batch,
            atlas,
            fx + 8.0,
            fy + 28.0,
            fw - 14.0,
            10.0,
            snap.mana / snap.max_mana.max(1.0),
            rgba(68, 152, 255, 245),
            rgba(32, 86, 198, 245),
            &mp_label,
        );

        // Stamina bar (Dodge)
        let st_label = format!("STA {:.0}/{:.0}", snap.stamina, snap.max_stamina);
        draw_bar(
            batch,
            atlas,
            fx + 8.0,
            fy + 40.0,
            fw - 14.0,
            9.0,
            snap.stamina / snap.max_stamina.max(1.0),
            rgba(92, 224, 134, 245),
            rgba(38, 154, 82, 245),
            &st_label,
        );

        // RPG XP bar
        let xp_frac = (snap.xp as f32) / (snap.xp_next.max(1) as f32);
        let xp_label = format!("XP {}/{}", snap.xp, snap.xp_next);
        draw_bar(
            batch,
            atlas,
            fx + 8.0,
            fy + 51.0,
            fw - 14.0,
            9.0,
            xp_frac,
            rgba(186, 112, 255, 245),
            rgba(116, 52, 198, 245),
            &xp_label,
        );

        // Unspent stat points pill
        if snap.stat_points > 0 {
            let pill = format!("+{} Puntos! [Pulsa K]", snap.stat_points);
            let pw = HudBatch::text_width(atlas, &pill) + 12.0;
            fill_framed_box(
                batch,
                atlas,
                fx,
                fy + fh + 4.0,
                pw,
                14.0,
                rgba(28, 72, 42, 225),
                rgba(18, 48, 28, 235),
                rgba(116, 255, 156, 235),
            );
            batch.text(
                atlas,
                &pill,
                fx + 6.0,
                fy + fh + 7.0,
                rgba(176, 255, 198, 255),
                true,
            );
        }

        // Active Buff Badges below top-left frame
        let mut buff_y = fy + fh + if snap.stat_points > 0 { 22.0 } else { 4.0 };
        if snap.warcry_ticks > 0 {
            let btxt = format!("FURIA +35% ({:.1}s)", snap.warcry_ticks as f32 / 20.0);
            let bw = HudBatch::text_width(atlas, &btxt) + 10.0;
            fill_framed_box(
                batch,
                atlas,
                fx,
                buff_y,
                bw,
                13.0,
                rgba(110, 32, 24, 215),
                rgba(70, 18, 14, 225),
                rgba(255, 128, 72, 230),
            );
            batch.text(atlas, &btxt, fx + 5.0, buff_y + 2.5, rgba(255, 220, 160, 255), true);
            buff_y += 15.0;
        }
        if snap.phantom_ticks > 0 {
            let btxt = format!("FANTASMA 100% CRIT ({:.1}s)", snap.phantom_ticks as f32 / 20.0);
            let bw = HudBatch::text_width(atlas, &btxt) + 10.0;
            fill_framed_box(
                batch,
                atlas,
                fx,
                buff_y,
                bw,
                13.0,
                rgba(62, 26, 98, 215),
                rgba(38, 16, 66, 225),
                rgba(196, 126, 255, 230),
            );
            batch.text(atlas, &btxt, fx + 5.0, buff_y + 2.5, rgba(235, 198, 255, 255), true);
        }

        // ============================================================
        // 2. TOP-CENTER: RPG Boss Health Bar (when a Boss is active)
        // ============================================================
        if let Some(boss) = &snap.active_boss {
            let bw = 210.0;
            let bx = (w - bw) * 0.5;
            let by = 10.0;
            fill_framed_box(
                batch,
                atlas,
                bx - 4.0,
                by - 2.0,
                bw + 8.0,
                28.0,
                rgba(32, 10, 14, 220),
                rgba(18, 6, 10, 230),
                rgba(255, 86, 86, 240),
            );
            let btitle = format!("JEFE LV.{} — {}", boss.level, boss.name);
            let btw = HudBatch::text_width(atlas, &btitle);
            batch.text(
                atlas,
                &btitle,
                bx + (bw - btw) * 0.5,
                by + 1.0,
                rgba(255, 214, 108, 255),
                true,
            );
            let bhp = format!("{:.0} / {:.0} HP", boss.health, boss.max_health);
            draw_bar(
                batch,
                atlas,
                bx,
                by + 12.0,
                bw,
                11.0,
                boss.health / boss.max_health.max(1.0),
                rgba(230, 42, 62, 250),
                rgba(130, 16, 32, 250),
                &bhp,
            );
        }

        // ============================================================
        // 3. TOP-RIGHT: Quest Tracker + Combo Counter
        // ============================================================
        let qw = 148.0;
        let qx = w - qw - 8.0;
        let qy = 8.0;
        let qh = 44.0;
        fill_framed_box(
            batch,
            atlas,
            qx,
            qy,
            qw,
            qh,
            dark_top,
            dark_bot,
            rgba(250, 204, 88, 200),
        );
        batch.text(
            atlas,
            &snap.quest.title,
            qx + 6.0,
            qy + 4.0,
            rgba(255, 218, 102, 255),
            true,
        );
        batch.text(
            atlas,
            &snap.quest.objective,
            qx + 6.0,
            qy + 15.0,
            rgba(225, 232, 245, 240),
            true,
        );
        let q_frac = (snap.quest.progress as f32) / (snap.quest.target.max(1) as f32);
        let q_label = format!("{}/{}", snap.quest.progress, snap.quest.target);
        draw_bar(
            batch,
            atlas,
            qx + 6.0,
            qy + 28.0,
            qw - 12.0,
            10.0,
            q_frac,
            rgba(248, 198, 68, 245),
            rgba(186, 126, 26, 245),
            &q_label,
        );

        // Live Combo Meter below Quest Tracker
        if snap.combo >= 2 {
            let cy = qy + qh + 6.0;
            let ctxt = format!("COMBO x{}  (+{}% DANO)", snap.combo, (snap.combo.min(20) * 2));
            let cw = HudBatch::text_width(atlas, &ctxt) + 14.0;
            let cx = w - cw - 8.0;
            fill_framed_box(
                batch,
                atlas,
                cx,
                cy,
                cw,
                18.0,
                rgba(98, 28, 16, 225),
                rgba(54, 14, 10, 235),
                rgba(255, 184, 56, 245),
            );
            batch.text(
                atlas,
                &ctxt,
                cx + 7.0,
                cy + 5.0,
                rgba(255, 228, 112, 255),
                true,
            );
        }

        // ============================================================
        // 4. BOTTOM-RIGHT: 4 Active Skills Bar (Z/X/C/V) + Dodge (R)
        // ============================================================
        let skills = snap.class.skills();
        let slot_w = 34.0;
        let slot_h = 34.0;
        let gap = 4.0;
        let total_w = 5.0 * slot_w + 4.0 * gap;
        let sx0 = (w - total_w - 10.0).max(w * 0.5 + 98.0);
        let sy0 = h - slot_h - 8.0;

        for (i, skill) in skills.iter().enumerate() {
            let sx = sx0 + (i as f32) * (slot_w + gap);
            let cd = snap.skill_cooldowns[i];
            let max_cd = snap.skill_max_cooldowns[i].max(1);
            let ready = cd == 0 && snap.mana >= skill.mana_cost;
            let [sr, sg, sb] = skill.color;
            let border = if ready {
                rgba(sr, sg, sb, 255)
            } else {
                rgba(95, 102, 118, 200)
            };
            fill_framed_box(batch, atlas, sx, sy0, slot_w, slot_h, dark_top, dark_bot, border);

            // Top colored header strip
            batch.fill(
                atlas,
                sx + 1.0,
                sy0 + 1.0,
                slot_w - 2.0,
                3.0,
                if ready {
                    rgba(sr, sg, sb, 235)
                } else {
                    rgba(70, 74, 86, 180)
                },
            );

            // Key badge
            batch.text(
                atlas,
                skill.key,
                sx + 3.0,
                sy0 + 5.0,
                if ready {
                    rgba(255, 240, 150, 255)
                } else {
                    rgba(155, 160, 175, 220)
                },
                true,
            );

            // Mana cost top-right
            let mp_s = format!("{:.0}", skill.mana_cost);
            let mp_w = HudBatch::text_width(atlas, &mp_s);
            batch.text(
                atlas,
                &mp_s,
                sx + slot_w - mp_w - 3.0,
                sy0 + 5.0,
                rgba(116, 192, 255, 235),
                true,
            );

            // Short name centered
            let nw = HudBatch::text_width(atlas, skill.short_name);
            batch.text(
                atlas,
                skill.short_name,
                sx + (slot_w - nw) * 0.5,
                sy0 + 21.0,
                if ready {
                    rgba(245, 248, 255, 255)
                } else {
                    rgba(150, 155, 168, 210)
                },
                true,
            );

            // Cooldown sweep overlay
            if cd > 0 {
                let frac = (cd as f32) / (max_cd as f32);
                let ch = (slot_h - 2.0) * frac.clamp(0.0, 1.0);
                batch.fill(
                    atlas,
                    sx + 1.0,
                    sy0 + slot_h - 1.0 - ch,
                    slot_w - 2.0,
                    ch,
                    rgba(10, 12, 20, 170),
                );
                let cd_txt = format!("{:.1}", (cd as f32) / 20.0);
                let cw = HudBatch::text_width(atlas, &cd_txt);
                batch.text(
                    atlas,
                    &cd_txt,
                    sx + (slot_w - cw) * 0.5,
                    sy0 + 13.0,
                    rgba(255, 148, 120, 255),
                    true,
                );
            }
        }

        // 5th slot: Dodge Roll [R]
        let rx = sx0 + 4.0 * (slot_w + gap);
        let dodge_ready = snap.dodge_cooldown == 0 && snap.stamina >= snap.class.dodge_stamina_cost();
        let dborder = if dodge_ready {
            rgba(98, 235, 156, 250)
        } else {
            rgba(90, 96, 112, 200)
        };
        fill_framed_box(batch, atlas, rx, sy0, slot_w, slot_h, dark_top, dark_bot, dborder);
        batch.fill(atlas, rx + 1.0, sy0 + 1.0, slot_w - 2.0, 3.0, dborder);
        batch.text(atlas, "R", rx + 3.0, sy0 + 5.0, rgba(168, 255, 198, 255), true);
        let dw = HudBatch::text_width(atlas, "Dodge");
        batch.text(
            atlas,
            "Dodge",
            rx + (slot_w - dw) * 0.5,
            sy0 + 21.0,
            if dodge_ready {
                rgba(235, 255, 245, 255)
            } else {
                rgba(150, 155, 168, 210)
            },
            true,
        );
        if snap.dodge_cooldown > 0 {
            let frac = (snap.dodge_cooldown as f32) / (snap.dodge_max_cooldown.max(1) as f32);
            let ch = (slot_h - 2.0) * frac.clamp(0.0, 1.0);
            batch.fill(
                atlas,
                rx + 1.0,
                sy0 + slot_h - 1.0 - ch,
                slot_w - 2.0,
                ch,
                rgba(10, 12, 20, 170),
            );
        }

        // Subtle keybind hint in bottom-left
        let hint = "[K] Personaje RPG  |  /rpg help";
        batch.text(atlas, hint, 8.0, h - 12.0, rgba(190, 200, 220, 185), true);

        // ============================================================
        // 5. FLOATING COMBAT POPUPS & BANNERS
        // ============================================================
        let mut float_y = h * 0.32;
        for popup in snap.popups.iter().rev() {
            let alpha = ((popup.ticks_left as f32 / popup.max_ticks.max(1) as f32) * 2.2)
                .clamp(0.0, 1.0);
            let a = (alpha * 255.0) as u8;
            let [pr, pg, pb] = popup.color;
            let tw = HudBatch::text_width(atlas, &popup.text);
            let px = (w - tw) * 0.5;
            if popup.banner {
                let by = h * 0.21;
                fill_framed_box(
                    batch,
                    atlas,
                    px - 10.0,
                    by - 4.0,
                    tw + 20.0,
                    18.0,
                    rgba(18, 16, 28, (alpha * 215.0) as u8),
                    rgba(10, 10, 18, (alpha * 225.0) as u8),
                    rgba(pr, pg, pb, a),
                );
                batch.text(atlas, &popup.text, px, by + 1.0, rgba(pr, pg, pb, a), true);
            } else {
                batch.text(atlas, &popup.text, px, float_y, rgba(pr, pg, pb, a), true);
                float_y -= 12.0;
            }
        }

        // ============================================================
        // 6. INTERACTIVE RPG CHARACTER / CLASS / STATS PANEL (`K`)
        // ============================================================
        if self.rpg.menu_open {
            self.draw_rpg_character_panel(batch, &snap);
        }
    }

    fn draw_rpg_character_panel(&self, batch: &mut HudBatch, snap: &RpgHudSnapshot) {
        let atlas = &self.gui.atlas;
        let w = batch.width;
        let h = batch.height;
        let pw = 292.0;
        let ph = 188.0;
        let x = ((w - pw) * 0.5).floor();
        let y = ((h - ph) * 0.5).floor();
        let [ar, ag, ab] = snap.class.accent_rgb();
        let accent = rgba(ar, ag, ab, 250);

        fill_framed_box(
            batch,
            atlas,
            x,
            y,
            pw,
            ph,
            rgba(16, 18, 30, 240),
            rgba(10, 11, 20, 246),
            accent,
        );
        batch.fill(atlas, x + 1.0, y + 1.0, pw - 2.0, 20.0, rgba(ar, ag, ab, 50));

        let title = format!(
            "HOJA DE HEROE — {} ({})  LV.{}",
            snap.class.display_name(),
            snap.class.title(),
            snap.level
        );
        batch.text(atlas, &title, x + 8.0, y + 7.0, rgba(255, 232, 132, 255), true);

        let close_hint = "[K/ESC]";
        let cw = HudBatch::text_width(atlas, close_hint);
        batch.text(atlas, close_hint, x + pw - cw - 8.0, y + 7.0, rgba(195, 202, 220, 220), true);

        // Passive line
        let passive = format!("Pasiva: {}", snap.class.passive_desc());
        batch.text(atlas, &passive, x + 8.0, y + 26.0, rgba(195, 220, 255, 245), true);

        // Left Column: Attributes & Allocation
        let lx = x + 8.0;
        let mut ly = y + 42.0;
        let pts_hdr = format!("ATRIBUTOS (Puntos libres: {})", snap.stat_points);
        batch.text(
            atlas,
            &pts_hdr,
            lx,
            ly,
            if snap.stat_points > 0 {
                rgba(126, 255, 166, 255)
            } else {
                rgba(220, 225, 240, 235)
            },
            true,
        );
        ly += 13.0;

        let rows = [
            ("[1] STR (Fuerza)", snap.str_stat, "+6% Dano fisico"),
            ("[2] DEX (Destreza)", snap.dex_stat, "+1.5% Crit & Stamina"),
            ("[3] INT (Magia)", snap.int_stat, "+8 Mana & +6% Hechizo"),
            ("[4] VIT (Vitalidad)", snap.vit_stat, "+1.0 HP Max"),
            ("[5] LCK (Suerte)", snap.lck_stat, "+8% Oro & Botin"),
        ];
        for (name, val, bonus) in rows {
            let line = format!("{}: {}  ({})", name, val, bonus);
            batch.text(atlas, &line, lx, ly, rgba(238, 242, 252, 245), true);
            ly += 12.0;
        }

        // Combat Summary
        ly += 4.0;
        let summary = format!(
            "Oro: {}g | Enemigos: {} | Jefes: {}",
            snap.gold, snap.total_kills, snap.bosses_slain
        );
        batch.text(atlas, &summary, lx, ly, rgba(255, 218, 102, 245), true);

        // Bottom section: Class Switch + Boss Summon
        let by = y + ph - 44.0;
        batch.fill(atlas, x + 6.0, by - 4.0, pw - 12.0, 1.0, rgba(255, 255, 255, 40));
        batch.text(
            atlas,
            "CAMBIAR CLASE:  [F6] Guerrero  [F7] Mago  [F8] Picaro  [F9] Paladin",
            x + 8.0,
            by + 2.0,
            rgba(215, 225, 248, 245),
            true,
        );
        batch.text(
            atlas,
            "ACCIONES:  [B] Invocar Jefe RPG  |  [H] Curar Todo  |  [R] Dodge",
            x + 8.0,
            by + 16.0,
            rgba(255, 176, 120, 250),
            true,
        );
        batch.text(
            atlas,
            "HABILIDADES:  [Z] Basica  [X] Utilidad  [C] Area  [V] Ultimate",
            x + 8.0,
            by + 30.0,
            rgba(165, 230, 255, 245),
            true,
        );
    }
}
