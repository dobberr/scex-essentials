//! Player utility commands (FTB Essentials + CMI):
//! `/fly`, `/flyspeed`, `/walkspeed`, `/god`, `/heal`, `/feed`, `/ext`, `/repair`,
//! `/hat`, `/trash`, `/ec`, portable workstations (`/craft`, `/anvil`, etc.),
//! `/near`, `/suicide`, `/afk`, `/nick`.

use crate::commands::{arg_int, arg_number, arg_player, arg_string, require_player};
use crate::config::ScexConfig;
use crate::storage::{AfkState, CooldownKind, PendingTrash, RuntimeState, SavedLocation};
use crate::text_ui::{
    self, COLOR_ACCENT, COLOR_ERROR, COLOR_HIGHLIGHT, COLOR_INFO, COLOR_MUTED, COLOR_SUCCESS,
    COLOR_WARN, format_duration_secs, format_uuid,
};
use mod_api::{
    CommandInvocation, CommandSource, ItemStack, PlayerInventoryKind, PlayerInventoryMove,
    PlayerRef, ServerHost, Text,
};

const HELMET_SLOT: u32 = 39;

fn resolve_self_or_target(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &RuntimeState,
    allow_self: bool,
    perm_name: &str,
) -> Option<(PlayerRef, String, bool)> {
    if let Some(target) = arg_player(cmd, "target") {
        let name = target
            .name(host)
            .unwrap_or_else(|| format_uuid(target.uuid()));
        return Some((target, name, true));
    }
    let caller = require_player(host, source, cfg, state)?;
    if !allow_self && caller.op_level < 2 {
        let _ = caller.player.tell(
            host,
            text_ui::error(
                &cfg.general.prefix,
                format!("Your role does not have {perm_name} enabled."),
            ),
        );
        return None;
    }
    Some((caller.player, caller.name, false))
}

pub fn cmd_fly(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &RuntimeState,
) {
    let allow_self = match source {
        CommandSource::Player { player, permission } => {
            let op = player.permission_level(host).unwrap_or(permission.level());
            let (_, role) = cfg.resolve_role(
                player.uuid(),
                &player.name(host).unwrap_or_default(),
                op,
                &state.world.role_overrides,
            );
            role.allow_fly
        }
        _ => true,
    };

    let Some((target, target_name, is_other)) =
        resolve_self_or_target(host, source, cmd, cfg, state, allow_self, "/fly")
    else {
        return;
    };
    let brand = &cfg.general.prefix;
    let Some(mut abilities) = target.abilities(host) else {
        text_ui::reply(
            host,
            source,
            text_ui::error(brand, "Could not read the player's ability state."),
        );
        return;
    };

    abilities.may_fly = !abilities.may_fly;
    if !abilities.may_fly {
        abilities.flying = false;
    }
    let _ = target.set_abilities(host, abilities);
    let _ = target.entity().reset_fall_distance(host);

    let status = if abilities.may_fly {
        "enabled"
    } else {
        "disabled"
    };
    let _ = target.tell(host, text_ui::success(brand, format!("Flight mode {status}.")));
    if is_other {
        text_ui::reply(
            host,
            source,
            text_ui::success(
                brand,
                format!("Toggled flight mode for {target_name}: {status}."),
            ),
        );
    }
}

pub fn cmd_speed(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    fly: bool,
) {
    let brand = &cfg.general.prefix;
    let Some(mult_raw) = arg_number(cmd, "speed") else {
        return;
    };
    let mult = mult_raw.clamp(0.1, 10.0) as f32;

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

    let Some(mut abilities) = target.abilities(host) else {
        return;
    };
    let label = if fly {
        abilities.fly_speed = (0.05 * mult).clamp(0.005, 1.0);
        "fly speed"
    } else {
        abilities.walk_speed = (0.10 * mult).clamp(0.01, 1.0);
        "walk speed"
    };
    let walk_speed = abilities.walk_speed;
    let _ = target.set_abilities(host, abilities);
    if !fly {
        // `walkingSpeed` only drives the client's field of view; the speed itself is the
        // movement-speed attribute, which vanilla seeds from it only when the player loads.
        if let Some(living) = host.living(target.entity()) {
            let _ =
                living.set_attribute_base(host, "minecraft:movement_speed", f64::from(walk_speed));
        }
    }
    let name = target.name(host).unwrap_or_default();
    text_ui::reply(
        host,
        source,
        text_ui::success(
            brand,
            format!("Set {name}'s {label} to {mult:.1}x (1.0 is the vanilla default)."),
        ),
    );
}

pub fn cmd_god(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let allow_self = match source {
        CommandSource::Player { player, permission } => {
            let op = player.permission_level(host).unwrap_or(permission.level());
            let (_, role) = cfg.resolve_role(
                player.uuid(),
                &player.name(host).unwrap_or_default(),
                op,
                &state.world.role_overrides,
            );
            role.allow_god
        }
        _ => true,
    };

    let Some((target, target_name, is_other)) =
        resolve_self_or_target(host, source, cmd, cfg, state, allow_self, "/god")
    else {
        return;
    };
    let brand = &cfg.general.prefix;
    let uuid = target.uuid();
    let entity_id = target.entity().id() as i32;
    state.entity_id_to_uuid.insert(entity_id, uuid);

    let enabled = if state.god_players.remove(&uuid) {
        false
    } else {
        state.god_players.insert(uuid);
        let _ = target.entity().extinguish_fire(host);
        true
    };

    let status = if enabled { "enabled" } else { "disabled" };
    let _ = target.tell(
        host,
        text_ui::success(brand, format!("God mode {status}.")),
    );
    if is_other {
        text_ui::reply(
            host,
            source,
            text_ui::success(
                brand,
                format!("Toggled god mode for {target_name}: {status}."),
            ),
        );
    }
}

pub fn cmd_heal(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = &cfg.general.prefix;
    let target_arg = arg_player(cmd, "target");
    let mut self_caller = None;

    let (target, target_name, is_other) = if let Some(t) = target_arg {
        let name = t.name(host).unwrap_or_else(|| format_uuid(t.uuid()));
        (t, name, true)
    } else {
        let Some(caller) = require_player(host, source, cfg, state) else {
            return;
        };
        if !caller.role.allow_heal && caller.op_level < 2 {
            let _ = caller.player.tell(
                host,
                text_ui::error(brand, "Your role does not have /heal enabled."),
            );
            return;
        }
        if !caller.role.bypass_cooldowns
            && let Some(rem) = state.check_cooldown(caller.uuid, CooldownKind::Heal)
        {
            let _ = caller.player.tell(
                host,
                text_ui::warn(
                    brand,
                    format!("/heal on cooldown, please wait {}.", format_duration_secs(rem)),
                ),
            );
            return;
        }
        let p = caller.player;
        let n = caller.name.clone();
        self_caller = Some(caller);
        (p, n, false)
    };

    let entity = target.entity();
    if let Some(living) = host.living(entity) {
        let max_hp = living.max_health(host).unwrap_or(20.0);
        let _ = living.set_health(host, max_hp);
    }
    let _ = entity.extinguish_fire(host);
    if let Some(max_air) = entity.max_air_supply(host) {
        let _ = entity.set_air_supply(host, max_air);
    }
    let _ = target.set_food_level(host, 20);
    let _ = target.set_saturation(host, 20.0);
    let _ = target.set_exhaustion(host, 0.0);

    if let Some(caller) = self_caller
        && !caller.role.bypass_cooldowns
    {
        state.set_cooldown(
            caller.uuid,
            CooldownKind::Heal,
            caller.role.heal_cooldown_secs,
        );
    }

    let _ = target.tell(
        host,
        text_ui::success(brand, "Health, hunger, and status fully restored!"),
    );
    if is_other {
        text_ui::reply(
            host,
            source,
            text_ui::success(brand, format!("Healed player {target_name}.")),
        );
    }
}

pub fn cmd_feed(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = &cfg.general.prefix;
    let target_arg = arg_player(cmd, "target");
    let mut self_caller = None;

    let (target, target_name, is_other) = if let Some(t) = target_arg {
        let name = t.name(host).unwrap_or_else(|| format_uuid(t.uuid()));
        (t, name, true)
    } else {
        let Some(caller) = require_player(host, source, cfg, state) else {
            return;
        };
        if !caller.role.allow_feed && caller.op_level < 2 {
            let _ = caller.player.tell(
                host,
                text_ui::error(brand, "Your role does not have /feed enabled."),
            );
            return;
        }
        if !caller.role.bypass_cooldowns
            && let Some(rem) = state.check_cooldown(caller.uuid, CooldownKind::Feed)
        {
            let _ = caller.player.tell(
                host,
                text_ui::warn(
                    brand,
                    format!("/feed on cooldown, please wait {}.", format_duration_secs(rem)),
                ),
            );
            return;
        }
        let p = caller.player;
        let n = caller.name.clone();
        self_caller = Some(caller);
        (p, n, false)
    };

    let _ = target.set_food_level(host, 20);
    let _ = target.set_saturation(host, 20.0);
    let _ = target.set_exhaustion(host, 0.0);

    if let Some(caller) = self_caller
        && !caller.role.bypass_cooldowns
    {
        state.set_cooldown(
            caller.uuid,
            CooldownKind::Feed,
            caller.role.feed_cooldown_secs,
        );
    }

    let _ = target.tell(host, text_ui::success(brand, "Hunger and saturation restored!"));
    if is_other {
        text_ui::reply(
            host,
            source,
            text_ui::success(brand, format!("Fed player {target_name}.")),
        );
    }
}

pub fn cmd_ext(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &RuntimeState,
) {
    let allow_self = match source {
        CommandSource::Player { player, permission } => {
            let op = player.permission_level(host).unwrap_or(permission.level());
            let (_, role) = cfg.resolve_role(
                player.uuid(),
                &player.name(host).unwrap_or_default(),
                op,
                &state.world.role_overrides,
            );
            role.allow_ext
        }
        _ => true,
    };

    let Some((target, target_name, is_other)) =
        resolve_self_or_target(host, source, cmd, cfg, state, allow_self, "/ext")
    else {
        return;
    };
    let brand = &cfg.general.prefix;
    let _ = target.entity().extinguish_fire(host);
    let _ = target.tell(host, text_ui::success(brand, "The fire on you has been extinguished."));
    if is_other {
        text_ui::reply(
            host,
            source,
            text_ui::success(brand, format!("Extinguished the fire on {target_name}.")),
        );
    }
}

pub fn cmd_repair(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let Some(caller) = require_player(host, source, cfg, state) else {
        return;
    };
    let brand = &cfg.general.prefix;
    if !caller.role.allow_repair && caller.op_level < 2 {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, "Your role does not have /repair enabled."),
        );
        return;
    }
    if !caller.role.bypass_cooldowns
        && let Some(rem) = state.check_cooldown(caller.uuid, CooldownKind::Repair)
    {
        let _ = caller.player.tell(
            host,
            text_ui::warn(
                brand,
                format!("/repair on cooldown, please wait {}.", format_duration_secs(rem)),
            ),
        );
        return;
    }

    let mode = arg_string(cmd, "mode").unwrap_or("hand");
    let Some(slots) = caller.player.inventory_slots(host) else {
        return;
    };

    if mode.eq_ignore_ascii_case("all") {
        if !caller.role.allow_repair_all && caller.op_level < 2 {
            let _ = caller.player.tell(
                host,
                text_ui::error(brand, "Your role does not have `/repair all` (full inventory repair) enabled."),
            );
            return;
        }
        let mut count = 0usize;
        for (slot, mut stack) in slots {
            if stack.is_damaged() {
                stack.set_damage(0);
                if caller
                    .player
                    .set_inventory_slot(host, slot, Some(stack))
                    .is_ok()
                {
                    count += 1;
                }
            }
        }
        if count == 0 {
            let _ = caller
                .player
                .tell(host, text_ui::info(brand, "No damaged items to repair in your inventory."));
            return;
        }
        if !caller.role.bypass_cooldowns {
            state.set_cooldown(
                caller.uuid,
                CooldownKind::Repair,
                caller.role.repair_cooldown_secs,
            );
        }
        let _ = caller.player.tell(
            host,
            text_ui::success(
                brand,
                format!("Successfully repaired {count} damaged items across your inventory and equipment!"),
            ),
        );
    } else {
        let Some(selected) = caller.player.selected_slot(host) else {
            return;
        };
        let slot_u32 = selected as u32;
        let Some((_, mut stack)) = slots.into_iter().find(|(s, _)| *s == slot_u32) else {
            let _ = caller.player.tell(
                host,
                text_ui::warn(brand, "Hold the item you want to repair in your main hand first."),
            );
            return;
        };
        if !stack.is_damaged() {
            let _ = caller
                .player
                .tell(host, text_ui::info(brand, "The item in your main hand is undamaged; no repair needed."));
            return;
        }
        let item_id = stack.item().id(host);
        stack.set_damage(0);
        match caller
            .player
            .set_inventory_slot(host, slot_u32, Some(stack))
        {
            Ok(()) => {
                if !caller.role.bypass_cooldowns {
                    state.set_cooldown(
                        caller.uuid,
                        CooldownKind::Repair,
                        caller.role.repair_cooldown_secs,
                    );
                }
                let _ = caller.player.tell(
                    host,
                    text_ui::success(brand, format!("Repaired the main-hand item `{item_id}`!")),
                );
            }
            Err(_) => {
                let _ = caller
                    .player
                    .tell(host, text_ui::error(brand, "Could not write to the main-hand slot."));
            }
        }
    }
}

pub fn cmd_hat(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cfg: &ScexConfig,
    state: &RuntimeState,
) {
    let Some(caller) = require_player(host, source, cfg, state) else {
        return;
    };
    let brand = &cfg.general.prefix;
    if !caller.role.allow_hat {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, "Your role does not have /hat enabled."),
        );
        return;
    }

    let Some(selected) = caller.player.selected_slot(host) else {
        return;
    };
    let hand_slot = selected as u32;
    let Some(slots) = caller.player.inventory_slots(host) else {
        return;
    };

    let mut hand_stack: Option<ItemStack> = None;
    let mut head_stack: Option<ItemStack> = None;
    for (slot, stack) in slots {
        if slot == hand_slot {
            hand_stack = Some(stack);
        } else if slot == HELMET_SLOT {
            head_stack = Some(stack);
        }
    }

    let Some(new_hat) = hand_stack else {
        let _ = caller.player.tell(
            host,
            text_ui::warn(brand, "Hold the item you want to wear on your head in your main hand first!"),
        );
        return;
    };

    let hat_id = new_hat.item().id(host);
    if caller
        .player
        .set_inventory_slot(host, HELMET_SLOT, Some(new_hat))
        .is_ok()
        && caller
            .player
            .set_inventory_slot(host, hand_slot, head_stack)
            .is_ok()
    {
        let _ = caller.player.tell(
            host,
            text_ui::success(brand, format!("Put `{hat_id}` on your head!")),
        );
    } else {
        let _ = caller
            .player
            .tell(host, text_ui::error(brand, "That item cannot be placed in the helmet slot."));
    }
}

/// How long a `/trash` prompt can be confirmed: 30 seconds.
const TRASH_CONFIRM_TICKS: u64 = 600;

pub fn cmd_trash(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let Some(caller) = require_player(host, source, cfg, state) else {
        return;
    };
    let brand = &cfg.general.prefix;
    if !caller.role.allow_trash {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, "Your role does not have /trash enabled."),
        );
        return;
    }

    let Some(selected) = caller.player.selected_slot(host) else {
        return;
    };
    let hand_slot = selected as u32;
    let hand_stack = caller
        .player
        .inventory_slots(host)
        .and_then(|slots| slots.into_iter().find(|(s, _)| *s == hand_slot))
        .map(|(_, st)| st);

    let Some(stack) = hand_stack else {
        let _ = caller
            .player
            .tell(host, text_ui::info(brand, "Your main hand is empty; nothing to destroy."));
        return;
    };

    let item_id = stack.item().id(host);
    let count = stack.count();
    let confirmed = arg_string(cmd, "confirm").is_some_and(|s| s.eq_ignore_ascii_case("confirm"));

    if !confirmed {
        // Remember exactly what was shown, so the confirm destroys that stack and nothing else.
        state.pending_trash.insert(
            caller.uuid,
            PendingTrash {
                slot: hand_slot,
                stack: stack.clone(),
                expires_tick: state.current_tick.saturating_add(TRASH_CONFIRM_TICKS),
            },
        );
        let prompt = text_ui::prefix(brand)
            .append(text_ui::colored(
                format!("This will permanently destroy the main-hand item `{item_id}` ×{count}:"),
                COLOR_WARN,
            ))
            .append(text_ui::run_button(
                "[🗑 Click to confirm]",
                COLOR_ERROR,
                "/trash confirm",
                "Permanently destroy the main-hand item (cannot be undone)",
            ));
        let _ = caller.player.tell(host, prompt);
        return;
    }

    let pending = state.pending_trash.remove(&caller.uuid);
    let matches = pending.is_some_and(|p| {
        p.slot == hand_slot && p.stack == stack && state.current_tick <= p.expires_tick
    });
    if !matches {
        let _ = caller.player.tell(
            host,
            text_ui::warn(
                brand,
                "The main-hand item differs from the confirmed one, or the confirmation expired; nothing was destroyed. Run /trash again.",
            ),
        );
        return;
    }

    if caller
        .player
        .set_inventory_slot(host, hand_slot, None)
        .is_ok()
    {
        let _ = caller.player.tell(
            host,
            text_ui::success(brand, format!("Destroyed `{item_id}` ×{count}.")),
        );
    }
}

pub fn cmd_ec(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &RuntimeState,
) {
    let Some(caller) = require_player(host, source, cfg, state) else {
        return;
    };
    let brand = &cfg.general.prefix;
    if !caller.role.allow_ec {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, "Your role does not have the portable Ender Chest (/ec) enabled."),
        );
        return;
    }

    match cmd.literals.get(1).map(String::as_str) {
        Some("take") => {
            let Some(slot_raw) = arg_int(cmd, "slot") else {
                return;
            };
            if !(0..=26).contains(&slot_raw) {
                let _ = caller
                    .player
                    .tell(host, text_ui::error(brand, "Ender Chest slots range from 0 to 26."));
                return;
            }
            let slot = slot_raw as u32;
            let Some(entries) = caller.player.ender_chest(host) else {
                return;
            };
            let Some((_, expected)) = entries.into_iter().find(|(s, _)| *s == slot) else {
                let _ = caller.player.tell(
                    host,
                    text_ui::warn(brand, format!("Ender Chest slot #{slot} is empty.")),
                );
                return;
            };
            let item_id = expected.item().id(host);
            let count = expected.count();
            let req = PlayerInventoryMove::new(
                (caller.uuid, PlayerInventoryKind::Ender, slot),
                expected,
                (caller.uuid, PlayerInventoryKind::Player),
            );
            match host.server_move_inventory_stack(&req) {
                Ok(()) => {
                    let _ = caller.player.tell(
                        host,
                        text_ui::success(
                            brand,
                            format!("Took `{item_id}` ×{count} out of Ender Chest slot #{slot}."),
                        ),
                    );
                }
                Err(err) => {
                    let _ = caller.player.tell(
                        host,
                        text_ui::error(brand, format!("Take failed (check for a free inventory slot): {err}")),
                    );
                }
            }
        }
        Some("put") => {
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
                    text_ui::warn(brand, "Hold the item you want to store in your main hand first."),
                );
                return;
            };
            let item_id = expected.item().id(host);
            let count = expected.count();

            if let Some(explicit_slot) = arg_int(cmd, "slot") {
                if !(0..=26).contains(&explicit_slot) {
                    let _ = caller
                        .player
                        .tell(host, text_ui::error(brand, "Ender Chest slots range from 0 to 26."));
                    return;
                }
                let target_slot = explicit_slot as u32;
                let occupied = caller
                    .player
                    .ender_chest(host)
                    .is_some_and(|e| e.iter().any(|(s, _)| *s == target_slot));
                if occupied {
                    let _ = caller.player.tell(
                        host,
                        text_ui::warn(brand, format!("Ender Chest slot #{target_slot} is already occupied.")),
                    );
                    return;
                }
                if caller
                    .player
                    .set_ender_chest_slot(host, target_slot, Some(expected))
                    .is_ok()
                    && caller
                        .player
                        .set_inventory_slot(host, hand_slot, None)
                        .is_ok()
                {
                    let _ = caller.player.tell(
                        host,
                        text_ui::success(
                            brand,
                            format!("Stored `{item_id}` ×{count} in Ender Chest slot #{target_slot}."),
                        ),
                    );
                }
                return;
            }

            let req = PlayerInventoryMove::new(
                (caller.uuid, PlayerInventoryKind::Player, hand_slot),
                expected,
                (caller.uuid, PlayerInventoryKind::Ender),
            );
            match host.server_move_inventory_stack(&req) {
                Ok(()) => {
                    let _ = caller.player.tell(
                        host,
                        text_ui::success(brand, format!("Stored `{item_id}` ×{count} in the Ender Chest.")),
                    );
                }
                Err(err) => {
                    let _ = caller.player.tell(
                        host,
                        text_ui::error(brand, format!("Store failed (the Ender Chest may be full): {err}")),
                    );
                }
            }
        }
        _ => {
            let entries = caller.player.ender_chest(host).unwrap_or_default();
            let _ = caller.player.tell(
                host,
                text_ui::prefix(brand)
                    .append(text_ui::bold(
                        format!("Portable Ender Chest ({}/27 slots used) ", entries.len()),
                        COLOR_HIGHLIGHT,
                    ))
                    .append(text_ui::run_button(
                        "[⬆ Store main-hand item]",
                        COLOR_ACCENT,
                        "/ec put",
                        "Click to store the main-hand item in your Ender Chest",
                    )),
            );
            if entries.is_empty() {
                let _ = caller.player.tell(
                    host,
                    text_ui::colored(
                        "  (Ender Chest is empty; hold an item and run /ec put to store it)",
                        COLOR_MUTED,
                    ),
                );
                return;
            }
            for (slot, stack) in entries {
                let item_id = stack.item().id(host);
                let dmg_note = if stack.is_damaged() {
                    format!(" [damage:{}]", stack.damage())
                } else {
                    String::new()
                };
                let row = Text::literal(format!("  #{slot:02} "))
                    .with_style(text_ui::style_color(COLOR_MUTED))
                    .append(text_ui::colored(
                        format!("{item_id} ×{}{dmg_note} ", stack.count()),
                        COLOR_INFO,
                    ))
                    .append(text_ui::run_button(
                        "[Take]",
                        COLOR_SUCCESS,
                        format!("/ec take {slot}"),
                        format!("Take the item in slot #{slot} into your inventory"),
                    ));
                let _ = caller.player.tell(host, row);
            }
        }
    }
}

pub fn cmd_station(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cfg: &ScexConfig,
    state: &RuntimeState,
    menu_id: &str,
    label: &str,
) {
    let Some(caller) = require_player(host, source, cfg, state) else {
        return;
    };
    let brand = &cfg.general.prefix;
    if !caller.role.allow_stations {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, format!("Your role does not allow {label}.")),
        );
        return;
    }

    let menu_key = host
        .menu_keys()
        .into_iter()
        .find(|key| key.id(host) == menu_id);

    let Some(menu_key) = menu_key else {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, format!("Vanilla menu type `{menu_id}` not found.")),
        );
        return;
    };

    if let Err(err) = caller
        .player
        .open_station(host, menu_key, Vec::new(), Vec::new())
    {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, format!("Could not open {label}: {err:?}")),
        );
    }
}

pub fn cmd_near(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &RuntimeState,
) {
    let Some(caller) = require_player(host, source, cfg, state) else {
        return;
    };
    let brand = &cfg.general.prefix;
    if !caller.role.allow_near {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, "Your role does not have /near enabled."),
        );
        return;
    }

    let radius = arg_int(cmd, "radius")
        .map(|r| (r as f64).clamp(8.0, cfg.diagnostics.max_near_radius))
        .unwrap_or(cfg.diagnostics.default_near_radius);
    let max_sq = radius * radius;

    let Some(my_dim) = caller.player.dimension(host) else {
        return;
    };
    let Some(my_pos) = caller.player.entity().position(host) else {
        return;
    };

    let mut nearby: Vec<(String, f64, &'static str)> = Vec::new();
    for other in host.players().server_players() {
        let other_uuid = other.uuid();
        if other_uuid == caller.uuid {
            continue;
        }
        if state.vanished_players.contains(&other_uuid) && caller.op_level < 2 {
            continue;
        }
        if other.dimension(host).as_ref() != Some(&my_dim) {
            continue;
        }
        let Some(pos) = other.entity().position(host) else {
            continue;
        };
        let dx = pos[0] - my_pos[0];
        let dy = pos[1] - my_pos[1];
        let dz = pos[2] - my_pos[2];
        let dist_sq = dx * dx + dy * dy + dz * dz;
        if dist_sq <= max_sq {
            let name = other.name(host).unwrap_or_else(|| format_uuid(other_uuid));
            nearby.push((name, dist_sq.sqrt(), compass_dir(dx, dz)));
        }
    }

    nearby.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    if nearby.is_empty() {
        let _ = caller.player.tell(
            host,
            text_ui::info(brand, format!("No other players within {radius:.0} blocks.")),
        );
        return;
    }

    let summary: Vec<String> = nearby
        .iter()
        .map(|(n, d, dir)| format!("{n} ({d:.1}m {dir})"))
        .collect();
    let _ = caller.player.tell(
        host,
        text_ui::info(
            brand,
            format!(
                "Players within {radius:.0} blocks ({}): {}",
                nearby.len(),
                summary.join(", ")
            ),
        ),
    );
}

fn compass_dir(dx: f64, dz: f64) -> &'static str {
    let deg = dz.atan2(dx).to_degrees();
    // +X = East (0°), +Z = South (90°), -X = West (±180°), -Z = North (-90°)
    if (-22.5..22.5).contains(&deg) {
        "East"
    } else if (22.5..67.5).contains(&deg) {
        "Southeast"
    } else if (67.5..112.5).contains(&deg) {
        "South"
    } else if (112.5..157.5).contains(&deg) {
        "Southwest"
    } else if !(-157.5..157.5).contains(&deg) {
        "West"
    } else if (-157.5..-112.5).contains(&deg) {
        "Northwest"
    } else if (-112.5..-67.5).contains(&deg) {
        "North"
    } else {
        "Northeast"
    }
}

pub fn cmd_suicide(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = &cfg.general.prefix;
    let CommandSource::Player { player, .. } = source else {
        text_ui::reply(host, source, text_ui::error(brand, "This command can only be run by a player."));
        return;
    };
    // The kill below fires `player_died` while this command still holds the runtime
    // locks, so that hook is skipped; record the death point here instead.
    if cfg.teleport.record_back_on_death
        && let Some(loc) = SavedLocation::from_player(host, *player)
    {
        state
            .world
            .back_locations
            .insert(format_uuid(player.uuid()), loc);
        let _ = state.world.save(host);
    }
    let entity = player.entity();
    let killed = entity
        .hurt(host, "minecraft:generic_kill", 10_000.0, None, None)
        .unwrap_or(false);
    if !killed && let Some(living) = host.living(entity) {
        let _ = living.set_health(host, 0.0);
    }
    let _ = player.tell(
        host,
        text_ui::info(brand, "You chose to end your life (use /back to return to your death point)."),
    );
}

pub fn cmd_afk(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    if !cfg.afk.enabled {
        return;
    }
    let Some(caller) = require_player(host, source, cfg, state) else {
        return;
    };
    let brand = &cfg.general.prefix;
    let reason = arg_string(cmd, "reason")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);

    let tick = state.current_tick;
    let entry = state.afk.entry(caller.uuid).or_insert(AfkState {
        last_active_tick: tick,
        is_afk: false,
        reason: None,
    });

    entry.is_afk = !entry.is_afk;
    entry.last_active_tick = tick;
    entry.reason = if entry.is_afk { reason.clone() } else { None };
    let now_afk = entry.is_afk;

    if cfg.afk.ignore_sleeping && !state.vanished_players.contains(&caller.uuid) {
        let _ = caller.player.set_sleep_ignored(host, now_afk);
    }

    if now_afk {
        let suffix = reason.map(|r| format!(" ({r})")).unwrap_or_default();
        if cfg.afk.broadcast_afk && !state.vanished_players.contains(&caller.uuid) {
            let _ = host.messages().broadcast(text_ui::info(
                brand,
                format!("* {} is now AFK{suffix}.", caller.name),
            ));
        } else {
            let _ = caller.player.tell(
                host,
                text_ui::info(brand, format!("You are now AFK{suffix}.")),
            );
        }
    } else if cfg.afk.broadcast_afk && !state.vanished_players.contains(&caller.uuid) {
        let _ = host.messages().broadcast(text_ui::info(
            brand,
            format!("* {} is back from AFK.", caller.name),
        ));
    } else {
        let _ = caller
            .player
            .tell(host, text_ui::info(brand, "You are no longer AFK."));
    }
}

pub fn cmd_nick(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &ScexConfig,
    state: &mut RuntimeState,
) {
    let Some(caller) = require_player(host, source, cfg, state) else {
        return;
    };
    let brand = &cfg.general.prefix;
    if !caller.role.allow_nick {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, "Your role does not have /nick enabled."),
        );
        return;
    }

    let uuid_key = format_uuid(caller.uuid);
    let raw = arg_string(cmd, "nickname").map(str::trim).unwrap_or("off");

    if raw.is_empty() || raw.eq_ignore_ascii_case("off") || raw.eq_ignore_ascii_case("clear") {
        let _ = caller.player.set_nickname(host, None);
        let _ = caller.player.set_list_name(host, None);
        state.world.nicknames.remove(&uuid_key);
        let _ = state.world.save(host);
        let _ = caller
            .player
            .tell(host, text_ui::success(brand, "Restored the vanilla name display."));
        return;
    }

    if raw.chars().count() > 24 || raw.chars().any(is_hidden_or_format_char) {
        let _ = caller.player.tell(
            host,
            text_ui::error(
                brand,
                "Nicknames must be 1-24 characters and may not contain control, format, or invisible characters.",
            ),
        );
        return;
    }

    if host.messages().text_allowed(raw) == Some(false) {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, "That nickname was rejected by the server's chat filter."),
        );
        return;
    }

    // A nickname may not pass for another player: neither their name nor their nickname.
    let own_name = caller.player.name(host).unwrap_or_default();
    let taken_by_name = !raw.eq_ignore_ascii_case(&own_name)
        && (host
            .players()
            .player_by_name(raw)
            .is_some_and(|p| p.uuid() != caller.uuid)
            || host
                .profile_by_name(raw)
                .is_some_and(|p| p.uuid != caller.uuid)
            || state
                .world
                .seen_players
                .iter()
                .any(|(key, rec)| *key != uuid_key && rec.name.eq_ignore_ascii_case(raw)));
    let taken_by_nick = state
        .world
        .nicknames
        .iter()
        .any(|(key, nick)| *key != uuid_key && nick.eq_ignore_ascii_case(raw));
    if taken_by_name || taken_by_nick {
        let _ = caller.player.tell(
            host,
            text_ui::error(brand, "That nickname matches another player's name or nickname and cannot be used."),
        );
        return;
    }

    let _ = caller.player.set_nickname(host, Some(raw));
    let _ = caller.player.set_list_name(
        host,
        Some(text_ui::colored(format!("~{raw}"), COLOR_ACCENT)),
    );
    state.world.nicknames.insert(uuid_key, raw.to_owned());
    let _ = state.world.save(host);
    let _ = caller.player.tell(
        host,
        text_ui::success(
            brand,
            format!("Your display nickname is now `{raw}` (run `/nick off` to reset)."),
        ),
    );
}

/// Characters a nickname may not carry: control characters, the `§` format code, and the
/// invisible or direction-changing ones that let a name look like another (zero-width spaces
/// and joiners, bidi controls, soft hyphen, byte-order mark).
fn is_hidden_or_format_char(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '§' | '\u{00AD}'
                | '\u{034F}'
                | '\u{061C}'
                | '\u{115F}'
                | '\u{1160}'
                | '\u{180E}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{3164}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FEFF}'
                | '\u{FFA0}'
        )
}

#[cfg(test)]
mod tests {
    use super::is_hidden_or_format_char;

    #[test]
    fn nickname_refuses_invisible_and_format_characters() {
        for c in ['\u{200B}', '\u{202E}', '\u{FEFF}', '\u{00AD}', '§', '\n'] {
            assert!(is_hidden_or_format_char(c), "{c:?}");
        }
        assert!("Ægir_Steve-1".chars().all(|c| !is_hidden_or_format_char(c)));
    }
}
