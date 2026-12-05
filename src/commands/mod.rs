//! Command tree registration, dispatch, and tab completion for SCEX Essentials.

pub mod admin;
pub mod player_tools;
pub mod teleport;

use crate::config::{RoleSpec, ScexConfig};
use crate::storage::RuntimeState;
use crate::text_ui::{self, COLOR_ACCENT, COLOR_HIGHLIGHT, COLOR_INFO, COLOR_MUTED, format_uuid};
use mod_api::{
    Command, CommandArgumentValue, CommandInvocation, CommandSource, Flow, PlayerRef, ServerHost,
    Suggestion, TabCompleteEvent, Text,
};

/// Register all non-vanilla SCEX Essentials commands.
pub fn build_commands() -> Vec<Command> {
    vec![
        // Core & role management
        Command::new("scex"),
        Command::new("scex help"),
        Command::new("scex info"),
        Command::op("scex reload", 2).denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::op("scex setrole <target:word> <role:word>", 3)
            .denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::op("scex clearrole <target:word>", 3)
            .denied_message("[SCEX] 权限不足：需要管理员权限。"),
        // Homes
        Command::new("sethome [name:word]"),
        Command::new("home [name:word]"),
        Command::new("delhome <name:word>"),
        Command::new("homes"),
        // Warps
        Command::op("setwarp <name:word>", 2).denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::op("delwarp <name:word>", 2).denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::new("warp [name:word]"),
        Command::new("warps"),
        // Spawn
        Command::op("setspawn", 2).denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::new("spawn"),
        // TPA suite
        Command::new("tpa <target:player>"),
        Command::new("tpahere <target:player>"),
        Command::new("tpaccept [sender:word]"),
        Command::new("tpdeny [sender:word]"),
        Command::new("tpcancel"),
        // Back / RTP / Top
        Command::new("back"),
        Command::new("rtp"),
        Command::new("top"),
        // Player utilities (CMI / FTB Essentials)
        Command::new("fly"),
        Command::op("fly <target:player>", 2),
        Command::op("flyspeed <speed:number> [target:player]", 2),
        Command::op("walkspeed <speed:number> [target:player]", 2),
        Command::new("god"),
        Command::op("god <target:player>", 2),
        Command::new("heal"),
        Command::op("heal <target:player>", 2),
        Command::new("feed"),
        Command::op("feed <target:player>", 2),
        Command::new("ext"),
        Command::op("ext <target:player>", 2),
        Command::new("repair [mode:word]"),
        Command::new("hat"),
        Command::new("trash [confirm:word]"),
        Command::new("ec"),
        Command::new("ec take <slot:integer>"),
        Command::new("ec put [slot:integer]"),
        // Portable workstations (vanilla blockless station menus)
        Command::new("craft"),
        Command::new("anvil"),
        Command::new("grindstone"),
        Command::new("stonecutter"),
        Command::new("smithing"),
        // Social & status utilities
        Command::new("near [radius:integer]"),
        Command::new("suicide"),
        Command::new("afk [reason:text]"),
        Command::new("nick [nickname:text]"),
        Command::new("seen <target:word>"),
        // Moderation, online/offline inventory inspection & server diagnostics
        Command::op("invsee <target:word>", 2).denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::op("invsee <target:word> take <slot:integer>", 2),
        Command::op("invsee <target:word> give", 2),
        Command::op("invsee <target:word> clear <slot:integer>", 2),
        Command::op("endersee <target:word>", 2)
            .denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::op("endersee <target:word> take <slot:integer>", 2),
        Command::op("endersee <target:word> give", 2),
        Command::op("endersee <target:word> clear <slot:integer>", 2),
        Command::op("vanish [target:player]", 2)
            .denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::op("freeze <target:player>", 2)
            .denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::op("mute <target:word> [minutes:integer] [reason:text]", 2)
            .denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::op("unmute <target:word>", 2).denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::op("mutelist", 2).denied_message("[SCEX] 权限不足：需要管理员权限。"),
        Command::new("tps"),
        Command::op("tps sample [seconds:integer]", 2),
    ]
}

/// Extract the executing `PlayerRef`, UUID, username, OP level, and resolved `(role_name, RoleSpec)`.
pub struct CallerPlayer {
    pub player: PlayerRef,
    pub uuid: u128,
    pub name: String,
    pub op_level: u8,
    pub role_name: String,
    pub role: RoleSpec,
}

pub fn require_player(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cfg: &ScexConfig,
    state: &RuntimeState,
) -> Option<CallerPlayer> {
    match source {
        CommandSource::Player { player, permission } => {
            let uuid = player.uuid();
            let name = player.name(host).unwrap_or_else(|| format_uuid(uuid));
            let op_level = player
                .permission_level(host)
                .unwrap_or_else(|| permission.level())
                .max(permission.level());
            let (role_name, role) =
                cfg.resolve_role(uuid, &name, op_level, &state.world.role_overrides);
            Some(CallerPlayer {
                player: *player,
                uuid,
                name,
                op_level,
                role_name,
                role,
            })
        }
        _ => {
            text_ui::reply(
                host,
                source,
                text_ui::error(&cfg.general.prefix, "该指令仅限在线玩家在游戏内执行。"),
            );
            None
        }
    }
}

pub fn arg_string<'a>(cmd: &'a CommandInvocation, name: &str) -> Option<&'a str> {
    match cmd.argument(name)? {
        CommandArgumentValue::String(s) => Some(s.as_str()),
        CommandArgumentValue::Custom { value, .. } => Some(value.as_str()),
        _ => None,
    }
}

pub fn arg_int(cmd: &CommandInvocation, name: &str) -> Option<i32> {
    match cmd.argument(name)? {
        CommandArgumentValue::Integer(v) => Some(*v),
        _ => None,
    }
}

pub fn arg_number(cmd: &CommandInvocation, name: &str) -> Option<f64> {
    match cmd.argument(name)? {
        CommandArgumentValue::Number(v) => Some(*v),
        _ => None,
    }
}

pub fn arg_player(cmd: &CommandInvocation, name: &str) -> Option<PlayerRef> {
    match cmd.argument(name)? {
        CommandArgumentValue::Player(p) => Some(*p),
        _ => None,
    }
}

pub fn is_safe_point_name(name: &str) -> bool {
    (1..=24).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Dispatch a parsed command invocation; returns `Flow::Cancel` when handled by SCEX Essentials.
pub fn dispatch(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &mut ScexConfig,
    state: &mut RuntimeState,
) -> Flow {
    let Some(root) = cmd.literals.first().map(String::as_str) else {
        return Flow::Continue;
    };

    match root {
        "scex" => handle_scex_root(host, source, cmd, cfg, state),
        "sethome" => teleport::cmd_sethome(host, source, cmd, cfg, state),
        "home" => teleport::cmd_home(host, source, cmd, cfg, state),
        "delhome" => teleport::cmd_delhome(host, source, cmd, cfg, state),
        "homes" => teleport::cmd_homes(host, source, cfg, state),
        "setwarp" => teleport::cmd_setwarp(host, source, cmd, cfg, state),
        "delwarp" => teleport::cmd_delwarp(host, source, cmd, cfg, state),
        "warp" => teleport::cmd_warp(host, source, cmd, cfg, state),
        "warps" => teleport::cmd_warps(host, source, cfg, state),
        "setspawn" => teleport::cmd_setspawn(host, source, cfg, state),
        "spawn" => teleport::cmd_spawn(host, source, cfg, state),
        "tpa" => teleport::cmd_tpa(host, source, cmd, cfg, state, false),
        "tpahere" => teleport::cmd_tpa(host, source, cmd, cfg, state, true),
        "tpaccept" => teleport::cmd_tpaccept(host, source, cmd, cfg, state),
        "tpdeny" => teleport::cmd_tpdeny(host, source, cmd, cfg, state),
        "tpcancel" => teleport::cmd_tpcancel(host, source, cfg, state),
        "back" => teleport::cmd_back(host, source, cfg, state),
        "rtp" => teleport::cmd_rtp(host, source, cfg, state),
        "top" => teleport::cmd_top(host, source, cfg, state),
        "fly" => player_tools::cmd_fly(host, source, cmd, cfg, state),
        "flyspeed" => player_tools::cmd_speed(host, source, cmd, cfg, true),
        "walkspeed" => player_tools::cmd_speed(host, source, cmd, cfg, false),
        "god" => player_tools::cmd_god(host, source, cmd, cfg, state),
        "heal" => player_tools::cmd_heal(host, source, cmd, cfg, state),
        "feed" => player_tools::cmd_feed(host, source, cmd, cfg, state),
        "ext" => player_tools::cmd_ext(host, source, cmd, cfg, state),
        "repair" => player_tools::cmd_repair(host, source, cmd, cfg, state),
        "hat" => player_tools::cmd_hat(host, source, cfg, state),
        "trash" => player_tools::cmd_trash(host, source, cmd, cfg, state),
        "ec" => player_tools::cmd_ec(host, source, cmd, cfg, state),
        "craft" => {
            player_tools::cmd_station(host, source, cfg, state, "minecraft:crafting", "便携工作台")
        }
        "anvil" => {
            player_tools::cmd_station(host, source, cfg, state, "minecraft:anvil", "便携铁砧")
        }
        "grindstone" => {
            player_tools::cmd_station(host, source, cfg, state, "minecraft:grindstone", "便携砂轮")
        }
        "stonecutter" => player_tools::cmd_station(
            host,
            source,
            cfg,
            state,
            "minecraft:stonecutter",
            "便携切石机",
        ),
        "smithing" => {
            player_tools::cmd_station(host, source, cfg, state, "minecraft:smithing", "便携锻造台")
        }
        "near" => player_tools::cmd_near(host, source, cmd, cfg, state),
        "suicide" => player_tools::cmd_suicide(host, source, cfg),
        "afk" => player_tools::cmd_afk(host, source, cmd, cfg, state),
        "nick" => player_tools::cmd_nick(host, source, cmd, cfg, state),
        "seen" => admin::cmd_seen(host, source, cmd, cfg, state),
        "invsee" => admin::cmd_invsee(host, source, cmd, cfg, state, false),
        "endersee" => admin::cmd_invsee(host, source, cmd, cfg, state, true),
        "vanish" => admin::cmd_vanish(host, source, cmd, cfg, state),
        "freeze" => admin::cmd_freeze(host, source, cmd, cfg, state),
        "mute" => admin::cmd_mute(host, source, cmd, cfg, state),
        "unmute" => admin::cmd_unmute(host, source, cmd, cfg, state),
        "mutelist" => admin::cmd_mutelist(host, source, cfg, state),
        "tps" => admin::cmd_tps(host, source, cmd, cfg, state),
        _ => return Flow::Continue,
    }

    Flow::Cancel
}

fn handle_scex_root(
    host: &mut dyn ServerHost,
    source: &CommandSource,
    cmd: &CommandInvocation,
    cfg: &mut ScexConfig,
    state: &mut RuntimeState,
) {
    let brand = cfg.general.prefix.clone();
    match cmd.literals.get(1).map(String::as_str) {
        None | Some("help") => {
            let lines = [
                (
                    "传送系统",
                    "/sethome /home /delhome /homes /warp /warps /spawn /tpa /tpahere /tpaccept /tpdeny /back /rtp /top",
                ),
                (
                    "玩家工具",
                    "/hat /trash /ec /craft /anvil /grindstone /stonecutter /smithing /near /afk /nick /suicide",
                ),
                (
                    "进阶能力",
                    "/fly /god /heal /feed /ext /repair [all] /flyspeed /walkspeed",
                ),
                (
                    "管理诊断",
                    "/invsee /endersee (含离线) /vanish /freeze /mute /unmute /seen /tps [sample] /scex reload",
                ),
            ];
            text_ui::reply(
                host,
                source,
                text_ui::prefix(&brand).append(text_ui::bold(
                    "SCEX Essentials v0.1.0 指令速览",
                    COLOR_HIGHLIGHT,
                )),
            );
            for (cat, desc) in lines {
                let row = Text::literal("  • ")
                    .with_style(text_ui::style_color(COLOR_MUTED))
                    .append(text_ui::bold(format!("{cat}: "), COLOR_ACCENT))
                    .append(text_ui::colored(desc, COLOR_INFO));
                text_ui::reply(host, source, row);
            }
        }
        Some("info") => {
            let role_summary = if let CommandSource::Player { player, permission } = source {
                let uuid = player.uuid();
                let name = player.name(host).unwrap_or_default();
                let op = player.permission_level(host).unwrap_or(permission.level());
                let (rname, rspec) = cfg.resolve_role(uuid, &name, op, &state.world.role_overrides);
                format!(
                    "当前身份组: {rname} (家上限: {}, 读条: {}s)",
                    rspec.max_homes, rspec.warmup_secs
                )
            } else {
                "当前身份: 控制台 (Console)".to_owned()
            };
            let h_ver = host.horizon_version();
            let g_ver = host.game_version();
            text_ui::reply(
                host,
                source,
                text_ui::info(
                    &brand,
                    format!(
                        "Horizon {h_ver} (MC {g_ver}) | 已加载地标: {} | {role_summary}",
                        state.world.warps.len()
                    ),
                ),
            );
        }
        Some("reload") => {
            match mod_api::ConfigPath::new(crate::config::CONFIG_FILE_NAME)
                .map_err(|e| e.to_string())
                .and_then(|p| host.config_files().read(&p).map_err(|e| e.to_string()))
                .and_then(|bytes| String::from_utf8(bytes).map_err(|e| e.to_string()))
                .and_then(|text| ScexConfig::parse_toml(&text))
            {
                Ok(new_cfg) => {
                    *cfg = new_cfg;
                    state.world = crate::storage::WorldData::load(host);
                    text_ui::reply(
                        host,
                        source,
                        text_ui::success(&cfg.general.prefix, "配置与世界数据已热重载成功。"),
                    );
                }
                Err(err) => {
                    text_ui::reply(
                        host,
                        source,
                        text_ui::error(
                            &brand,
                            format!("重载 scex_essentials.toml 失败（保留原配置）: {err}"),
                        ),
                    );
                }
            }
        }
        Some("setrole") => {
            let Some(target_q) = arg_string(cmd, "target") else {
                return;
            };
            let Some(role_name) = arg_string(cmd, "role") else {
                return;
            };
            if !cfg.roles.contains_key(role_name) {
                let valid: Vec<&str> = cfg.roles.keys().map(String::as_str).collect();
                text_ui::reply(
                    host,
                    source,
                    text_ui::error(
                        &brand,
                        format!("未知身份组 `{role_name}`，可用组: {}", valid.join(", ")),
                    ),
                );
                return;
            }
            let key =
                if let Some((uuid, display)) = state.world.resolve_known_player(host, target_q) {
                    let k = format_uuid(uuid);
                    state.world.role_overrides.insert(k, role_name.to_owned());
                    let _ = state.world.save(host);
                    display
                } else {
                    let k = target_q.to_ascii_lowercase();
                    state.world.role_overrides.insert(k, role_name.to_owned());
                    let _ = state.world.save(host);
                    target_q.to_owned()
                };
            text_ui::reply(
                host,
                source,
                text_ui::success(
                    &brand,
                    format!("已将玩家 {key} 绑定至身份组 `{role_name}`。"),
                ),
            );
        }
        Some("clearrole") => {
            let Some(target_q) = arg_string(cmd, "target") else {
                return;
            };
            let mut removed = state
                .world
                .role_overrides
                .remove(&target_q.to_ascii_lowercase())
                .is_some();
            if let Some((uuid, _)) = state.world.resolve_known_player(host, target_q) {
                removed |= state
                    .world
                    .role_overrides
                    .remove(&format_uuid(uuid))
                    .is_some();
            }
            if removed {
                let _ = state.world.save(host);
                text_ui::reply(
                    host,
                    source,
                    text_ui::success(&brand, format!("已清除 {target_q} 的显式身份组覆盖。")),
                );
            } else {
                text_ui::reply(
                    host,
                    source,
                    text_ui::warn(&brand, format!("未找到 {target_q} 的身份组覆盖记录。")),
                );
            }
        }
        _ => {}
    }
}

/// Provide dynamic tab completions for homes, warps, TPA requesters, roles, and offline players.
pub fn handle_tab_complete(
    host: &mut dyn ServerHost,
    event: &mut TabCompleteEvent<'_>,
    cfg: &ScexConfig,
    state: &RuntimeState,
) {
    let raw = event.command.strip_prefix('/').unwrap_or(event.command);
    let has_trailing_space = raw.ends_with(' ');
    let tokens: Vec<&str> = raw.split_whitespace().collect();
    if tokens.is_empty() {
        return;
    }

    let (arg_index, typed_prefix) = if has_trailing_space {
        (tokens.len(), "")
    } else {
        (tokens.len() - 1, *tokens.last().unwrap_or(&""))
    };
    if arg_index == 0 {
        return;
    }

    let replace_end = event.command.len();
    let replace_start = replace_end.saturating_sub(typed_prefix.len());
    let range = (replace_start, replace_end);
    let prefix_lower = typed_prefix.to_ascii_lowercase();

    let mut candidates: Vec<String> = Vec::new();
    match (tokens[0], arg_index) {
        ("home" | "delhome", 1) => {
            let key = format_uuid(event.player);
            if let Some(homes) = state.world.homes.get(&key) {
                candidates.extend(homes.keys().cloned());
            }
        }
        ("warp" | "delwarp", 1) => {
            candidates.extend(state.world.warps.keys().cloned());
        }
        ("tpaccept" | "tpdeny", 1) => {
            for req in &state.tpa_requests {
                if req.target_uuid == event.player && req.expires_tick > state.current_tick {
                    candidates.push(req.sender_name.clone());
                }
            }
        }
        ("repair", 1) => {
            candidates.extend(["hand".to_owned(), "all".to_owned()]);
        }
        ("trash", 1) => {
            candidates.push("confirm".to_owned());
        }
        ("invsee" | "endersee" | "mute" | "unmute" | "seen", 1) => {
            for p in host.players().server_players() {
                if let Some(n) = p.name(host) {
                    candidates.push(n);
                }
            }
            for seen in state.world.seen_players.values() {
                if !candidates
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(&seen.name))
                {
                    candidates.push(seen.name.clone());
                }
            }
        }
        ("scex", 2) if tokens.get(1) == Some(&"setrole") => {
            for p in host.players().server_players() {
                if let Some(n) = p.name(host) {
                    candidates.push(n);
                }
            }
            for seen in state.world.seen_players.values() {
                if !candidates
                    .iter()
                    .any(|c| c.eq_ignore_ascii_case(&seen.name))
                {
                    candidates.push(seen.name.clone());
                }
            }
        }
        ("scex", 3) if tokens.get(1) == Some(&"setrole") => {
            candidates.extend(cfg.roles.keys().cloned());
        }
        _ => {}
    }

    for item in candidates {
        if item.to_ascii_lowercase().starts_with(&prefix_lower)
            && !event.suggestions.iter().any(|s| s.text == item)
        {
            event.suggestions.push(Suggestion::new(range, item));
        }
    }
}
