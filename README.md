# SCEX Essentials

A **100% pure-Rust server essentials and administration mod** (`id = "scex_essentials"`) built for **[Horizon](https://github.com/rianfalltwilight-lab/horizon)** (a pure-Rust implementation of the Minecraft: Java Edition `26.3` platform).

Benchmarked against **FTB Essentials**, it also folds in **CMI**-style online/offline container inspection, portable workstations, role-based cooldowns/warmups, and live mob performance sampling. It strictly follows the **"don't reinvent the wheel"** principle: vanilla commands such as `/tp`, `/gamemode`, `/kick`, `/ban`, `/op`, `/whitelist`, `/msg`, `/time`, and `/weather` keep their vanilla behavior and are not overridden.

---

## ✨ Core features

- **Dual-mode architecture (WASM + Native)**: built on `horizon-mod-api` (`v0.2`). It compiles to a standard WebAssembly sandbox package (`.hmod`) that can be dropped into `horizon-mods/` of a server or singleplayer/LAN instance, and the source is fully compatible with Horizon native compilation (Native Mod).
- **Hot-reloadable tiered configuration**: automatically generates `config/scex_essentials.toml` (or a world-level `serverconfig/scex_essentials.toml`), with built-in `default` / `vip` / `mod` / `admin` tiers bound by OP level or explicit player UUID/name, controlling home limits, teleport warmups, per-command cooldowns, and feature toggles.
- **World state saved with the world**: homes, public warps, spawn, back points, nicknames, mutes, and join history are stored together in `<world>/horizon-mod-data/scex_essentials/world_state.json` and are automatically backed up and migrated with the map archive.
- **Rich interactive text**: chat messages use the `[SCEX]` theme colors; `/tpa`, `/homes`, `/warps`, `/trash`, `/ec`, and `/invsee` all provide clickable buttons and hover tooltips; teleport warmups count down live on the Action Bar and are interrupted by movement or damage.

---

## 📋 Command overview

### 1. Teleportation (FTB Essentials baseline + enhancements)

| Command | Permission | Description |
| --- | --- | --- |
| `/sethome [name]` | Everyone (limited by role cap) | Set a home at your current dimension and facing (default name `home`) |
| `/home [name]` | Everyone | Teleport home (goes directly if you have one home; shows a clickable list if you have several) |
| `/delhome <name>` | Everyone | Delete the named home (with dynamic tab completion of your own home names) |
| `/homes` | Everyone | List your saved homes (with dimension, coordinates, and `[Teleport]` / `[Delete]` buttons) |
| `/setwarp <name>` | OP ≥ 2 | Set a server-wide public warp |
| `/delwarp <name>` | OP ≥ 2 | Delete a server-wide public warp |
| `/warp [name]` / `/warps` | Everyone | Go to a warp or browse a clickable warp list (with dynamic tab completion) |
| `/setspawn` | OP ≥ 2 | Set the exact spawn point (including dimension and view, and sync the Overworld respawn point) |
| `/spawn` | Everyone | Return to the server spawn |
| `/tpa <player>` | Everyone | Request to teleport to the target player (they can click `[✔ Accept]` / `[✖ Deny]`) |
| `/tpahere <player>` | Everyone | Invite the target player to teleport to you |
| `/tpaccept [sender]` / `/tpdeny [sender]` | Everyone | Accept or deny a pending teleport request |
| `/tpcancel` | Everyone | Withdraw an outgoing TPA request and cancel an in-progress teleport warmup |
| `/back` | Role `allow_back` | Return to your position before the last teleport or your most recent death location (works across dimensions) |
| `/rtp` | Role `allow_rtp` | Randomly teleport inside the world border onto loaded safe ground (avoiding fluids and suffocating blocks) |
| `/top` | Role `allow_top` | Teleport to the highest safe surface directly above your current position |

### 2. Player utilities and portable workstations (CMI style)

| Command | Permission | Description |
| --- | --- | --- |
| `/hat` | Role `allow_hat` | Swap the main-hand item with the helmet slot and wear it on your head |
| `/trash [confirm]` | Role `allow_trash` | Safely destroy the main-hand item (second confirmation prevents accidents) |
| `/ec` / `/ec put [slot]` / `/ec take <slot>` | Role `allow_ec` | Portable Ender Chest overview with atomic take/store operations |
| `/craft` `/anvil` `/grindstone` `/stonecutter` `/smithing` | Role `allow_stations` | Open the vanilla crafting table, anvil, grindstone, stonecutter, and smithing table anywhere |
| `/fly [player]` | Role `allow_fly` / OP ≥ 2 | Toggle survival flight and clear fall damage |
| `/flyspeed <0.1~10> [player]` / `/walkspeed <0.1~10> [player]` | OP ≥ 2 | Adjust flight/walk speed by multiplier (`1.0` is the vanilla default) |
| `/god [player]` | Role `allow_god` / OP ≥ 2 | Toggle invincibility (blocks damage, knockback, and hurt flashes; does not block `/suicide`) |
| `/heal [player]` / `/feed [player]` / `/ext [player]` | Role toggle / OP ≥ 2 | Restore full health and air, refill hunger and saturation, extinguish fire |
| `/repair [hand\|all]` | Role `allow_repair` | Repair the durability of the main-hand item or all damaged equipment in your inventory |
| `/near [radius]` | Role `allow_near` | Find nearby players with distance and 8-way direction (vanished admins are hidden automatically) |
| `/afk [reason]` | Everyone | Manually toggle AFK or trigger it automatically on timeout (AFK players are excluded from the sleep count while AFK) |
| `/nick [nickname\|off]` | Role `allow_nick` | Customize the nickname shown in chat and the tab list (restored automatically on reconnect) |
| `/suicide` | Everyone | End your life and automatically record the death point for `/back` |

### 3. Server administration, offline inventory inspection, and performance diagnostics

| Command | Permission | Description |
| --- | --- | --- |
| `/invsee <target> [take <slot>\|give\|clear <slot>]` | OP ≥ 2 | View and transfer the 36-slot inventory + armor + offhand of **online or offline players** |
| `/endersee <target> [take <slot>\|give\|clear <slot>]` | OP ≥ 2 | View and transfer the 27-slot Ender Chest of **online or offline players** |
| `/vanish [player]` | OP ≥ 2 | Vanish mode (fully hides entities and the player list from non-admins; excluded from sleep counts) |
| `/freeze <player>` | OP ≥ 2 | Freeze/unfreeze the target player (movement blocked at a low level) |
| `/mute <target> [minutes] [reason]` / `/unmute <target>` / `/mutelist` | OP ≥ 2 | Timed or permanent mute (works on offline players, persisted) |
| `/seen <target>` | Everyone (admins also see coordinates) | Show a player's current online ping, or offline duration and last position |
| `/tps` | Everyone | Show live TPS, MSPT percentiles over the last 100 ticks (min/p50/p95/max), and chunk/entity stats |
| `/tps sample [seconds]` | OP ≥ 2 | Asynchronously start mob tick cost sampling; when it finishes, report the top 8 most expensive mob types and their dimensions |
| `/scex [help\|info\|reload\|setrole\|clearrole]` | Admin subcommands require OP ≥ 2/3 | Show help, hot-reload the configuration, and bind player roles |

---

## 🛠️ Build & installation

### Requirements

- The Rust toolchain specified by Horizon: `1.99.1` (with `rust-src` and the `wasm32-unknown-unknown` target)
- The `cargo-horizon-mod` CLI

### Building the `.hmod` package

```powershell
# Option 1: use the build script (supports pointing at a local Horizon source tree or a standalone SDK)
powershell -NoProfile -ExecutionPolicy Bypass -File .\scripts\build-hmod.ps1

# Option 2: build and verify directly in an environment with .horizon/sdk checked out
cargo horizon-mod build --wasm
cargo horizon-mod check target/horizon-mod/scex_essentials.hmod
```

Place the generated `target/horizon-mod/scex_essentials.hmod` into the `horizon-mods/` directory of your Horizon server or client instance to load and run it.

---

## 📄 License

This project is open source under the [MIT License](LICENSE).
