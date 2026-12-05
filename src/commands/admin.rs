//! Moderation, online/offline inventory inspection (`/invsee`, `/endersee`),
//! vanish, freeze, mute/unmute, `/seen`, and live TPS + mob profiler (`/tps`).

use crate::commands::{arg_int, arg_player, arg_string, require_player};
use crate::config::ScexConfig;
use crate::storage::{MobSampleTask, MuteRecord, RuntimeState};
use crate::text_ui::{
    self, COLOR_ACCENT, COLOR_ERROR, COLOR_HIGHLIGHT, COLOR_INFO, COLOR_MUTED, COLOR_SUCCESS,
    COLOR_WARN, dimension_label, format_duration_secs, format_uuid, unix_now_secs,
};
use mod_api::{
    CommandInvocation, CommandSource, MobTickCost, PlayerInventoryKind, PlayerInventoryMove,
    ServerHost, Text,
};

pub fn cmd_invsee(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
    ender: bool,
) {
    let brand = &cfg.general.prefix;
    let Some(target_query) = arg_string(cmd, "target") else {
        return;
    };
    let Some((target_uuid, target_name)) = state.world.resolve_known_player(host, target_query)
    else {
        text_ui::reply(
            host,
            source,
            text_ui::error(
                brand,
                format!(
                    "No online, cached, or join-history record found for player `{target_query}` (you can also enter a UUID directly)."
                ),
            ),
        );
        return;
    };

    let kind = if ender {
        PlayerInventoryKind::Ender
    } else {
        PlayerInventoryKind::Player
    };
    let cmd_root = if ender { "endersee" } else { "invsee" };
    let container_title = if ender {
        "Ender Chest"
    } else {
        "inventory and equipment"
    };

    match cmd.literals.get(1).map(String::as_str) {
        Some("take") => {
            let Some(caller) = require_player(host, source, cfg, state) else {
                return;
            };
            let Some(slot_raw) = arg_int(cmd, "slot") else {
                return;
            };
            if slot_raw < 0 {
                return;
            }
            let slot = slot_raw as u32;
            let snapshot = match host.server_player_inventory(target_uuid, kind) {
                Ok(s) => s,
                Err(err) => {
                    let _ = caller.player.tell(
                        host,
                        text_ui::error(
                            brand,
                            format!("Failed to read {target_name}'s {container_title}: {err}"),
                        ),
                    );
                    return;
                }
            };
            let Some(Some(expected)) = snapshot.slots.get(slot as usize).cloned() else {
                let _ = caller.player.tell(
                    host,
                    text_ui::warn(brand, format!("Slot #{slot} is currently empty.")),
                );
                return;
            };
            let item_id = expected.item().id(host);
            let count = expected.count();
            let req = PlayerInventoryMove::new(
                (target_uuid, kind, slot),
                expected,
                (caller.uuid, PlayerInventoryKind::Player),
            );
            match host.server_move_inventory_stack(&req) {
                Ok(()) => {
                    let mode_tag = if snapshot.online {
                        "online"
                    } else {
                        "offline save"
                    };
                    let _ = caller.player.tell(
                        host,
                        text_ui::success(
                            brand,
                            format!(
                                "Took `{item_id}` ×{count} from {target_name}'s ({mode_tag}) {container_title} slot #{slot}."
                            ),
                        ),
                    );
                }
                Err(err) => {
                    let _ = caller
                        .player
                        .tell(host, text_ui::error(brand, format!("Failed to move item: {err}")));
                }
            }
        }
        Some("give") => {
            let Some(caller) = require_player(host, source, cfg, state) else {
                return;
            };
            let Some(selected) = caller.player.selected_slot(host) else {
                return;
            };
            let hand_slot = selected as u32;
            let Some((_, expected)) = caller
                .player
                .inventory_slots(host)
                .and_then(|s| s.into_iter().find(|(idx, _)| *idx == hand_slot))
            else {
                let _ = caller.player.tell(
                    host,
                    text_ui::warn(brand, "Hold the item you want to put into the target player's container in your main hand first."),
                );
                return;
            };
            let item_id = expected.item().id(host);
            let count = expected.count();
            let req = PlayerInventoryMove::new(
                (caller.uuid, PlayerInventoryKind::Player, hand_slot),
                expected,
                (target_uuid, kind),
            );
            match host.server_move_inventory_stack(&req) {
                Ok(()) => {
                    let _ = caller.player.tell(
                        host,
                        text_ui::success(
                            brand,
                            format!("Put main-hand `{item_id}` ×{count} into {target_name}'s {container_title}."),
                        ),
                    );
                }
                Err(err) => {
                    let _ = caller
                        .player
                        .tell(host, text_ui::error(brand, format!("Failed to put item: {err}")));
                }
            }
        }
        Some("clear") => {
            let Some(slot_raw) = arg_int(cmd, "slot") else {
                return;
            };
            if slot_raw < 0 {
                return;
            }
            let slot = slot_raw as u32;
            let Some(online_target) = host.player(target_uuid) else {
                text_ui::reply(
                    host,
                    source,
                    text_ui::warn(
                        brand,
                        format!(
                            "{target_name} is offline; to keep the save safe, first take the item with `/{cmd_root} {target_name} take {slot}`, then `/trash` it."
                        ),
                    ),
                );
                return;
            };
            let res = if ender {
                online_target.set_ender_chest_slot(host, slot, None)
            } else {
                online_target.set_inventory_slot(host, slot, None)
            };
            match res {
                Ok(()) => text_ui::reply(
                    host,
                    source,
                    text_ui::success(
                        brand,
                        format!("Cleared {container_title} slot #{slot} for online player {target_name}."),
                    ),
                ),
                Err(err) => text_ui::reply(
                    host,
                    source,
                    text_ui::error(brand, format!("Failed to clear slot: {err:?}")),
                ),
            }
        }
        _ => {
            let snapshot = match host.server_player_inventory(target_uuid, kind) {
                Ok(s) => s,
                Err(err) => {
                    text_ui::reply(
                        host,
                        source,
                        text_ui::error(
                            brand,
                            format!("Could not read {target_name}'s {container_title}: {err}"),
                        ),
                    );
                    return;
                }
            };

            let status_badge = if snapshot.online {
                "[Online]"
            } else {
                "[Offline Save]"
            };
            let badge_color = if snapshot.online {
                COLOR_SUCCESS
            } else {
                COLOR_WARN
            };

            let non_empty: Vec<(usize, &mod_api::ItemStack)> = snapshot
                .slots
                .iter()
                .enumerate()
                .filter_map(|(i, s)| s.as_ref().map(|st| (i, st)))
                .collect();

            let header = text_ui::prefix(brand)
                .append(text_ui::bold(
                    format!("{target_name}'s {container_title} "),
                    COLOR_HIGHLIGHT,
                ))
                .append(text_ui::bold(status_badge, badge_color))
                .append(text_ui::colored(
                    format!(" ({}/{} slots used) ", non_empty.len(), snapshot.slots.len()),
                    COLOR_MUTED,
                ))
                .append(text_ui::run_button(
                    "[⬆ Insert main-hand item]",
                    COLOR_ACCENT,
                    format!("/{cmd_root} {target_name} give"),
                    format!("Put your main-hand item into {target_name}'s {container_title}"),
                ));
            text_ui::reply(host, source, header);

            if non_empty.is_empty() {
                text_ui::reply(
                    host,
                    source,
                    text_ui::colored("  (container is empty)", COLOR_MUTED),
                );
                return;
            }

            for (slot, stack) in non_empty {
                let slot_tag = slot_label(ender, slot);
                let item_id = stack.item().id(host);
                let dmg = if stack.is_damaged() {
                    format!(" [damage:{}]", stack.damage())
                } else {
                    String::new()
                };
                let mut row = Text::literal(format!("  #{slot:02} {slot_tag} "))
                    .with_style(text_ui::style_color(COLOR_MUTED))
                    .append(text_ui::colored(
                        format!("{item_id} ×{}{dmg} ", stack.count()),
                        COLOR_INFO,
                    ))
                    .append(text_ui::run_button(
                        "[Take]",
                        COLOR_SUCCESS,
                        format!("/{cmd_root} {target_name} take {slot}"),
                        format!("Safely move this slot's item into your inventory"),
                    ));
                if snapshot.online {
                    row = row
                        .append(Text::literal(" "))
                        .append(text_ui::suggest_button(
                            "[Clear]",
                            COLOR_ERROR,
                            format!("/{cmd_root} {target_name} clear {slot}"),
                            "Click to fill the clear-slot command into chat",
                        ));
                }
                text_ui::reply(host, source, row);
            }
        }
    }
}

fn slot_label(ender: bool, slot: usize) -> &'static str {
    if ender {
        return "[Ender Chest]";
    }
    match slot {
        0..=8 => "[Hotbar]",
        9..=35 => "[Main Inventory]",
        36 => "[Boots]",
        37 => "[Leggings]",
        38 => "[Chestplate]",
        39 => "[Helmet]",
        40 => "[Offhand]",
        _ => "[Extra]",
    }
}

pub fn cmd_vanish(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = &cfg.general.prefix;
    let target = if let Some(t) = arg_player(cmd, "target") {
        t
    } else if let CommandSource::Player { player, .. } = source {
        *player
    } else {
        text_ui::reply(
            host,
            source,
            text_ui::error(brand, "Console must specify a target player."),
        );
        return;
    };

    let uuid = target.uuid();
    let name = target.name(host).unwrap_or_else(|| format_uuid(uuid));
    let vanished = if state.vanished_players.remove(&uuid) {
        let _ = target.hide(host, None);
        let _ = target.set_sleep_ignored(host, false);
        false
    } else {
        state.vanished_players.insert(uuid);
        let _ = target.hide(host, Some(2));
        let _ = target.set_sleep_ignored(host, true);
        true
    };

    let status = if vanished {
        "Vanish enabled (entities and player list fully hidden from non-admins)"
    } else {
        "Vanish disabled"
    };
    let _ = target.tell(host, text_ui::success(brand, status));
    if !matches!(source, CommandSource::Player { player, .. } if player.uuid() == uuid) {
        text_ui::reply(
            host,
            source,
            text_ui::success(brand, format!("Player {name}: {status}")),
        );
    }
}

pub fn cmd_freeze(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = &cfg.general.prefix;
    let Some(target) = arg_player(cmd, "target") else {
        return;
    };
    let uuid = target.uuid();
    let name = target.name(host).unwrap_or_else(|| format_uuid(uuid));

    if state.frozen_players.remove(&uuid) {
        let _ = target.tell(host, text_ui::success(brand, "An administrator has unfrozen you."));
        text_ui::reply(
            host,
            source,
            text_ui::success(brand, format!("Unfroze player {name}.")),
        );
    } else {
        state.frozen_players.insert(uuid);
        state.pending_teleports.remove(&uuid);
        let _ = target.entity().stop_riding(host);
        let _ = target.entity().set_velocity(host, [0.0, 0.0, 0.0]);
        let _ = target.tell(
            host,
            text_ui::error(brand, "You have been frozen by an administrator; stay where you are for inspection!"),
        );
        text_ui::reply(
            host,
            source,
            text_ui::success(brand, format!("Froze player {name} (movement is blocked).")),
        );
    }
}

pub fn cmd_mute(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = &cfg.general.prefix;
    let Some(target_q) = arg_string(cmd, "target") else {
        return;
    };
    let Some((uuid, display_name)) = state.world.resolve_known_player(host, target_q) else {
        text_ui::reply(
            host,
            source,
            text_ui::error(brand, format!("No player `{target_q}` found.")),
        );
        return;
    };

    let minutes = arg_int(cmd, "minutes").filter(|m| *m > 0).map(|m| m as u64);
    let reason = arg_string(cmd, "reason")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Violating chat rules")
        .to_owned();
    let by = match source {
        CommandSource::Player { player, .. } => {
            player.name(host).unwrap_or_else(|| "Admin".to_owned())
        }
        _ => "Console".to_owned(),
    };

    let now = unix_now_secs();
    let until_unix_secs = minutes.map(|m| now.saturating_add(m * 60));
    state.world.mutes.insert(
        format_uuid(uuid),
        MuteRecord {
            until_unix_secs,
            reason: reason.clone(),
            muted_by: by,
            created_unix_secs: now,
        },
    );
    let _ = state.world.save(host);

    let dur_text = minutes
        .map(|m| format_duration_secs(m * 60))
        .unwrap_or_else(|| "permanent".to_owned());

    if let Some(online) = host.player(uuid) {
        let _ = online.tell(
            host,
            text_ui::error(
                brand,
                format!("You have been muted (duration: {dur_text}, reason: {reason})."),
            ),
        );
    }
    text_ui::reply(
        host,
        source,
        text_ui::success(
            brand,
            format!("Muted player {display_name} (duration: {dur_text}, reason: {reason})."),
        ),
    );
}

pub fn cmd_unmute(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = &cfg.general.prefix;
    let Some(target_q) = arg_string(cmd, "target") else {
        return;
    };
    let Some((uuid, display_name)) = state.world.resolve_known_player(host, target_q) else {
        text_ui::reply(
            host,
            source,
            text_ui::error(brand, format!("No player `{target_q}` found.")),
        );
        return;
    };

    if state.world.mutes.remove(&format_uuid(uuid)).is_some() {
        let _ = state.world.save(host);
        if let Some(online) = host.player(uuid) {
            let _ = online.tell(host, text_ui::success(brand, "Your mute has been lifted."));
        }
        text_ui::reply(
            host,
            source,
            text_ui::success(brand, format!("Unmuted player {display_name}.")),
        );
    } else {
        text_ui::reply(
            host,
            source,
            text_ui::info(brand, format!("Player {display_name} is not muted.")),
        );
    }
}

pub fn cmd_mutelist(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = &cfg.general.prefix;
    let now = unix_now_secs();
    state.world.mutes.retain(|_, m| m.is_active(now));
    if state.world.mutes.is_empty() {
        text_ui::reply(
            host,
            source,
            text_ui::info(brand, "There are no active mutes."),
        );
        return;
    }

    text_ui::reply(
        host,
        source,
        text_ui::prefix(brand).append(text_ui::bold(
            format!("Active mutes ({})", state.world.mutes.len()),
            COLOR_HIGHLIGHT,
        )),
    );
    for (uuid_str, rec) in &state.world.mutes {
        let who = state
            .world
            .seen_players
            .get(uuid_str)
            .map(|s| s.name.as_str())
            .unwrap_or(uuid_str.as_str());
        let rem = rec
            .remaining_secs(now)
            .map(format_duration_secs)
            .unwrap_or_else(|| "permanent".to_owned());
        text_ui::reply(
            host,
            source,
            text_ui::colored(
                format!(
                    "  • {who} — remaining: {rem} | reason: {} (muted by: {})",
                    rec.reason, rec.muted_by
                ),
                COLOR_INFO,
            ),
        );
    }
}

pub fn cmd_seen(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &RuntimeState,
) {
    let brand = &cfg.general.prefix;
    let Some(target_q) = arg_string(cmd, "target") else {
        return;
    };
    let caller_is_staff = source.permission().level() >= 2;

    if let Some(online) = host.players().player_by_name(target_q) {
        let uuid = online.uuid();
        if !state.vanished_players.contains(&uuid) || caller_is_staff {
            let name = online.name(host).unwrap_or_else(|| target_q.to_owned());
            let ping = online.latency(host).unwrap_or(0);
            let loc_info = if caller_is_staff {
                crate::storage::SavedLocation::from_player(host, online)
                    .map(|l| {
                        format!(
                            " | location: {} {}",
                            dimension_label(&l.dimension),
                            l.format_coords()
                        )
                    })
                    .unwrap_or_default()
            } else {
                String::new()
            };
            text_ui::reply(
                host,
                source,
                text_ui::success(
                    brand,
                    format!("Player {name} is online (ping: {ping}ms{loc_info})."),
                ),
            );
            return;
        }
    }

    let Some((uuid, name)) = state.world.resolve_known_player(host, target_q) else {
        text_ui::reply(
            host,
            source,
            text_ui::warn(brand, format!("No join record found for player `{target_q}`.")),
        );
        return;
    };

    let key = format_uuid(uuid);
    if let Some(seen) = state.world.seen_players.get(&key) {
        let elapsed = unix_now_secs().saturating_sub(seen.last_seen_unix_secs);
        let loc_note = if caller_is_staff {
            seen.last_location
                .as_ref()
                .map(|l| {
                    format!(
                        " | last location: {} {}",
                        dimension_label(&l.dimension),
                        l.format_coords()
                    )
                })
                .unwrap_or_default()
        } else {
            String::new()
        };
        text_ui::reply(
            host,
            source,
            text_ui::info(
                brand,
                format!(
                    "Player {} is offline; last active {} ago{loc_note}.",
                    seen.name,
                    format_duration_secs(elapsed)
                ),
            ),
        );
    } else {
        text_ui::reply(
            host,
            source,
            text_ui::info(brand, format!("Player {name} is offline (no detailed timestamp available).")),
        );
    }
}

pub fn cmd_tps(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = &cfg.general.prefix;

    if cmd.literals.get(1).map(String::as_str) == Some("sample") {
        if state.mob_sample.is_some() {
            text_ui::reply(
                host,
                source,
                text_ui::warn(brand, "A mob tick sampling task is already running; wait for its results."),
            );
            return;
        }
        let secs = arg_int(cmd, "seconds")
            .map(|s| (s as u64).clamp(1, 60))
            .unwrap_or(cfg.diagnostics.default_mob_sample_secs);

        if !host.mob_cost_sampling(true) {
            text_ui::reply(
                host,
                source,
                text_ui::error(brand, "Mob tick sampling is not supported in this environment."),
            );
            return;
        }
        let _ = host.take_mob_costs();
        let requester = match source {
            CommandSource::Player { player, .. } => Some(player.uuid()),
            _ => None,
        };
        state.mob_sample = Some(MobSampleTask {
            requester,
            end_tick: state.current_tick.saturating_add(secs * 20),
            duration_secs: secs,
        });
        text_ui::reply(
            host,
            source,
            text_ui::info(
                brand,
                format!("Started mob tick sampling for {secs} seconds; results will be reported automatically when done…"),
            ),
        );
        return;
    }

    let (target_rate, avg_mspt) = host.tick_stats();
    let live_tps = if avg_mspt > 0.000_1 {
        (1000.0 / avg_mspt).min(target_rate as f64)
    } else {
        target_rate as f64
    };

    let mut samples_ms: Vec<f64> = host
        .tick_times()
        .into_iter()
        .filter(|ns| *ns > 0)
        .map(|ns| ns as f64 / 1_000_000.0)
        .collect();
    samples_ms.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));

    let (min_ms, p50_ms, p95_ms, max_ms) = if samples_ms.is_empty() {
        (avg_mspt, avg_mspt, avg_mspt, avg_mspt)
    } else {
        let len = samples_ms.len();
        (
            samples_ms[0],
            samples_ms[(len * 50 / 100).min(len - 1)],
            samples_ms[(len * 95 / 100).min(len - 1)],
            samples_ms[len - 1],
        )
    };

    let tps_color = if live_tps >= (target_rate as f64) * 0.95 {
        COLOR_SUCCESS
    } else if live_tps >= (target_rate as f64) * 0.75 {
        COLOR_WARN
    } else {
        COLOR_ERROR
    };

    let online_count = host.players().server_players().len();
    let max_players = host.server_max_players().unwrap_or(0);
    let view_dist = host.server_view_distance().unwrap_or(0);
    let sim_dist = host.server_simulation_distance().unwrap_or(0);

    let mut total_entities = 0usize;
    let mut total_chunks = 0usize;
    for level in host.levels().list_levels() {
        total_entities += level.all_entities(host).map_or(0, |e| e.len());
        total_chunks += level.loaded_chunks(host).map_or(0, |c| c.len());
    }

    text_ui::reply(
        host,
        source,
        text_ui::prefix(brand)
            .append(text_ui::bold("Server performance diagnostics ", COLOR_HIGHLIGHT))
            .append(text_ui::bold(
                format!("TPS: {live_tps:.2}/{target_rate:.0}"),
                tps_color,
            ))
            .append(text_ui::colored(
                format!(" | average MSPT: {avg_mspt:.2}ms"),
                COLOR_INFO,
            )),
    );
    text_ui::reply(
        host,
        source,
        text_ui::colored(
            format!(
                "  • Last 100 ticks MSPT: min {min_ms:.2}ms / p50 {p50_ms:.2}ms / p95 {p95_ms:.2}ms / max {max_ms:.2}ms"
            ),
            COLOR_INFO,
        ),
    );
    text_ui::reply(
        host,
        source,
        text_ui::colored(
            format!(
                "  • Online: {online_count}/{max_players} | Loaded chunks: {total_chunks} | Entities: {total_entities} | View/simulation distance: {view_dist}/{sim_dist}"
            ),
            COLOR_MUTED,
        ),
    );
}

/// Finish an active `/tps sample` task in `server_tick` and deliver the ranked mob profiler output.
pub fn finish_mob_sample_if_due(
    host: &mut dyn ServerHost,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let due = state
        .mob_sample
        .as_ref()
        .is_some_and(|task| state.current_tick >= task.end_tick);
    if !due {
        return;
    }
    let Some(task) = state.mob_sample.take() else {
        return;
    };

    let costs: Vec<MobTickCost> = host.take_mob_costs();
    let _ = host.mob_cost_sampling(false);

    let brand = &cfg.general.prefix;
    let ticks = (task.duration_secs * 20).max(1) as f64;
    let mut lines: Vec<Text> = Vec::new();
    lines.push(text_ui::prefix(brand).append(text_ui::bold(
        format!("Mob tick sampling report ({}s)", task.duration_secs),
        COLOR_HIGHLIGHT,
    )));

    if costs.is_empty() {
        lines.push(text_ui::colored(
            "  (no mob entity ticks recorded during sampling)",
            COLOR_MUTED,
        ));
    } else {
        for (idx, entry) in costs.iter().take(8).enumerate() {
            let total_ms = entry.nanos as f64 / 1_000_000.0;
            let per_tick_ms = total_ms / ticks;
            lines.push(text_ui::colored(
                format!(
                    "  {}. {} ({}) — {:.3} ms/t (total {:.1}ms, {} entity ticks)",
                    idx + 1,
                    entry.kind,
                    dimension_label(&entry.dimension),
                    per_tick_ms,
                    total_ms,
                    entry.mob_ticks
                ),
                COLOR_INFO,
            ));
        }
    }

    if let Some(uuid) = task.requester {
        if let Some(player) = host.player(uuid) {
            for line in lines {
                let _ = player.tell(host, line);
            }
        }
    } else {
        for line in lines {
            let _ = host.messages().broadcast(line);
        }
    }
}
