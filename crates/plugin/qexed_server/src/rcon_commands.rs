//! RCON 命令分发：内置 `list` / `version` / `plugins` / `tps`，原生 Play 世界命令
//! （经 `qexed_play_world::commands::parse` 识别）交由 `PlayWorld::execute_console_command`，
//! 其余交给插件命令钩子（[`CoreSdk::invoke_server_command`]）。
//!
//! `console.rs` 与 RCON 共用同一个 [`RconHandler`] 实现，因此 stdin 控制台行为完全一致。

use std::sync::Arc;
use std::time::Instant;

use qexed_kernel::KernelShared;
use qexed_play_world::{PlayWorld, commands};
use qexed_plugin::HookRegistry;
use qexed_rcon::RconHandler;
use qexed_sdk_core::CoreSdk;

/// 启动时快照的插件信息（id、版本、是否启用）。
#[derive(Debug, Clone)]
pub struct PluginEntry {
    /// 插件 id。
    pub id: String,
    /// 插件版本。
    pub version: String,
    /// 是否启用。
    pub enabled: bool,
}

/// RCON 命令执行上下文。
pub struct RconContext {
    /// Core SDK（主版本与插件命令钩子）。
    pub core: CoreSdk,
    /// 钩子聚合表（在线玩家）。
    pub hooks: HookRegistry,
    /// 内核共享组件（tick 计数）。
    pub shared: Arc<KernelShared>,
    /// 最大玩家数（`list` 输出）。
    pub max_players: u32,
    /// 插件快照（`plugins` 输出）。
    pub plugins: Vec<PluginEntry>,
    /// 服务启动时间（`tps` 计算）。
    pub started: Instant,
    /// 原生 Play 世界句柄（与游戏内 `/` 共用同一命令解析与执行）。
    pub world: Option<Arc<PlayWorld>>,
}

impl RconContext {
    /// 服务端版本文本（`version` 输出）。
    pub fn version_text(&self) -> String {
        let protocol = self.core.primary_protocol();
        let game = self.core.primary_game_version().unwrap_or("unknown");
        format!(
            "This server is running qexed version {} (Minecraft {game} / protocol {protocol})",
            env!("CARGO_PKG_VERSION")
        )
    }

    /// 在线玩家列表文本（Paper 风格）。
    pub fn list_text(&self) -> String {
        let players = self.hooks.online_players();
        let names: Vec<String> = players.iter().map(|p| p.name.clone()).collect();
        let suffix = if names.is_empty() {
            String::new()
        } else {
            format!(" {}", names.join(", "))
        };
        format!(
            "There are {} of a max of {} players online:{}",
            players.len(),
            self.max_players,
            suffix
        )
    }

    /// 插件列表文本（Paper 风格）。
    pub fn plugins_text(&self) -> String {
        let enabled = self.plugins.iter().filter(|p| p.enabled).count();
        let mut out = format!("Server Plugins ({}):", enabled);
        for plugin in &self.plugins {
            if plugin.enabled {
                out.push_str(&format!("\n- {} ({})", plugin.id, plugin.version));
            }
        }
        out
    }

    /// TPS 文本：由调度器已完成 tick 数与启动后时长估算（封顶 20.0）。
    pub fn tps_text(&self) -> String {
        let elapsed = self.started.elapsed().as_secs_f64();
        let ticks = self.shared.scheduler_tick() as f64;
        let tps = if elapsed > 0.0 {
            (ticks / elapsed).min(20.0)
        } else {
            0.0
        };
        format!("TPS from last 1m, 5m, 15m: {tps:.1}, {tps:.1}, {tps:.1}")
    }

    /// 分派一条命令（已由 RCON 层去掉首尾空白与前导 `/`）。
    pub fn dispatch(&self, command: &str) -> String {
        let mut parts = command.split_whitespace();
        let Some(name) = parts.next() else {
            return String::new();
        };
        let args: Vec<&str> = parts.collect();
        let builtin = ["help", "list", "version", "plugins", "tps"];
        match name.to_ascii_lowercase().as_str() {
            "help" => {
                let mut out = format!("Available commands: {}", builtin.join(", "));
                let suffix = self.plugin_command_suffix();
                if !suffix.is_empty() {
                    out.push_str(&suffix);
                }
                out
            }
            "list" => self.list_text(),
            "version" => self.version_text(),
            "plugins" => self.plugins_text(),
            "tps" => self.tps_text(),
            other => {
                if let Some(world) = &self.world
                    && qexed_play_world::supports_native_world(self.core.primary_protocol())
                    && !matches!(commands::parse(command), commands::Command::Unknown(_))
                {
                    return world.execute_console_command(command).join("\n");
                }
                if let Some(output) = self.core.invoke_server_command(other, &args) {
                    return output;
                }
                format!(
                    "Unknown command `{other}`. Available: list, version, plugins, tps{}",
                    self.plugin_command_suffix()
                )
            }
        }
    }

    fn plugin_command_suffix(&self) -> String {
        let commands = self.core.server_commands();
        if commands.is_empty() {
            String::new()
        } else {
            let names: Vec<&str> = commands.iter().map(|c| c.name.as_str()).collect();
            format!(", {}", names.join(", "))
        }
    }
}

struct ContextHandler(RconContext);

impl RconHandler for ContextHandler {
    fn handle(&self, command: &str) -> String {
        self.0.dispatch(command)
    }
}

/// 构造可交给 `qexed_rcon::RconServer` 的命令处理器。
pub fn handler(ctx: RconContext) -> Arc<dyn RconHandler> {
    Arc::new(ContextHandler(ctx))
}

#[cfg(test)]
mod tests {
    use super::*;
    use qexed_kernel::PluginId;
    use qexed_kernel::EventBus;
    use qexed_sdk_core::ServerCommand;

    fn test_context() -> RconContext {
        let role = PluginId::new("test.plugin");
        RconContext {
            core: CoreSdk::new(),
            hooks: HookRegistry::new(EventBus::new()),
            shared: Arc::new(KernelShared::new(".")),
            max_players: 200,
            plugins: vec![
                PluginEntry {
                    id: "qexed.world.vanilla".to_string(),
                    version: "0.1.0".to_string(),
                    enabled: true,
                },
                PluginEntry {
                    id: "qexed.example".to_string(),
                    version: "0.1.0".to_string(),
                    enabled: true,
                },
            ],
            started: Instant::now(),
            world: None,
        }
        .tap_register(role)
    }

    trait TapRegister {
        fn tap_register(self, plugin: PluginId) -> Self;
    }

    impl TapRegister for RconContext {
        fn tap_register(self, plugin: PluginId) -> Self {
            self.core
                .register_server_command(
                    &plugin,
                    ServerCommand::new("echo", "echo args", |args| args.join(" ")),
                )
                .unwrap();
            self
        }
    }

    #[test]
    fn builtin_commands_match_paper_wording() {
        let ctx = test_context();
        assert!(ctx.dispatch("list").starts_with("There are 0 of a max of 200 players online:"));
        assert!(ctx.dispatch("version").contains("This server is running qexed version"));
        assert!(ctx.dispatch("version").contains("Minecraft 26.4.1 / protocol 779"));
        let plugins = ctx.dispatch("plugins");
        assert_eq!(
            plugins,
            "Server Plugins (2):\n- qexed.world.vanilla (0.1.0)\n- qexed.example (0.1.0)"
        );
        let tps = ctx.dispatch("tps");
        assert!(tps.starts_with("TPS from last 1m, 5m, 15m: "), "{tps}");
        assert!(tps.ends_with(", 0.0"), "{tps}");
        assert!(ctx.dispatch("").is_empty());
        let help = ctx.dispatch("help");
        assert!(help.contains("Available commands: help, list, version, plugins, tps"));
    }

    #[test]
    fn plugin_command_hook_dispatches_and_unknown_reports_available() {
        let ctx = test_context();
        assert_eq!(ctx.dispatch("echo hello world"), "hello world");
        let unknown = ctx.dispatch("missing");
        assert!(unknown.starts_with("Unknown command `missing`."), "{unknown}");
        assert!(unknown.contains("echo"), "{unknown}");
    }

    #[test]
    fn list_reports_online_players_from_hook_registry() {
        let ctx = test_context();
        let profile = qexed_packet::net_types::GameProfile {
            uuid: uuid::Uuid::nil(),
            username: "Steve".to_string(),
            properties: Vec::new(),
        };
        use qexed_play::PlayHooks;
        ctx.hooks.on_play_enter(777, &profile, &mut Vec::new());
        assert_eq!(
            ctx.dispatch("list"),
            "There are 1 of a max of 200 players online: Steve"
        );
        ctx.hooks.on_play_exit_profile(777, &profile);
        assert_eq!(
            ctx.dispatch("list"),
            "There are 0 of a max of 200 players online:"
        );
    }

    fn move_player_frame(x: f64, y: f64, z: f64) -> bytes::BytesMut {
        use qexed_play_world::codec::{SERVERBOUND_MOVE_PLAYER_POS, write_varint};
        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_MOVE_PLAYER_POS);
        frame.extend_from_slice(&x.to_be_bytes());
        frame.extend_from_slice(&y.to_be_bytes());
        frame.extend_from_slice(&z.to_be_bytes());
        frame.push(1);
        bytes::BytesMut::from(&frame[..])
    }

    fn chat_command_frame(command: &str) -> bytes::BytesMut {
        use qexed_play_world::codec::{SERVERBOUND_CHAT_COMMAND, write_varint};
        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_CHAT_COMMAND);
        write_varint(&mut frame, command.len() as i32);
        frame.extend_from_slice(command.as_bytes());
        bytes::BytesMut::from(&frame[..])
    }

    fn clear_creative_slot_frame(slot: i16) -> bytes::BytesMut {
        use qexed_play_world::codec::{SERVERBOUND_SET_CREATIVE_MODE_SLOT, write_varint};
        let mut frame = Vec::new();
        write_varint(&mut frame, SERVERBOUND_SET_CREATIVE_MODE_SLOT);
        frame.extend_from_slice(&slot.to_be_bytes());
        write_varint(&mut frame, 0); // count=0 表示空栈
        bytes::BytesMut::from(&frame[..])
    }

    fn setup_world_with_player() -> (std::sync::Arc<PlayWorld>, uuid::Uuid) {
        use qexed_kernel::{ChunkSource, EngineMode, PluginId};

        /// 最小全空气 779 区块 NBT（无 `sections` 条目），避免依赖测试专用构造入口。
        fn air_chunk_nbt(x: i32, z: i32) -> Vec<u8> {
            let mut out = vec![0x0a, 0x00, 0x00]; // TAG_Compound + 空根名
            out.extend_from_slice(&[0x03, 0x00, 0x04]);
            out.extend_from_slice(b"xPos");
            out.extend_from_slice(&x.to_be_bytes());
            out.extend_from_slice(&[0x03, 0x00, 0x04]);
            out.extend_from_slice(b"zPos");
            out.extend_from_slice(&z.to_be_bytes());
            out.extend_from_slice(&[0x09, 0x00, 0x08]);
            out.extend_from_slice(b"sections");
            out.push(0x0a); // 元素类型 TAG_Compound
            out.extend_from_slice(&0_i32.to_be_bytes()); // 长度 0
            out.push(0x00); // TAG_End
            out
        }

        struct AirChunkSource;
        impl ChunkSource for AirChunkSource {
            fn generate_chunk(&self, x: i32, z: i32) -> Result<Vec<u8>, String> {
                Ok(air_chunk_nbt(x, z))
            }
        }

        let core = CoreSdk::new();
        core.install_chunk(
            &PluginId::new("test.air_chunk"),
            Arc::new(AirChunkSource),
            EngineMode::Compatibility,
        );
        let world = PlayWorld::with_view_radius(core, 0);
        let alice = uuid::Uuid::from_u128(901);
        world.spawn_frames_for(&alice, "Alice");
        world.set_operator_for(Some(alice), "Alice", true);
        world.handle_inbound_for(&alice, &move_player_frame(8.5, 64.0, 8.5));
        world.handle_inbound_for(&alice, &clear_creative_slot_frame(36));
        (world, alice)
    }

    fn world_state(world: &PlayWorld, alice: &uuid::Uuid, ignore_mob_drops: bool) -> String {
        let session = world.session_snapshot(alice).expect("Alice session");
        let rotten_flesh = world.registry().item_id("minecraft:rotten_flesh");
        let inventory: Vec<(u32, i32)> = session
            .inventory
            .slots
            .iter()
            .map(|slot| {
                let entry = (slot.item, slot.count);
                // `/kill` 掉落物归属不同：将腐肉槽视作空槽而非删除该槽，
                // 保持背包槽位数一致（filter 会让两侧 Vec 长度不等）。
                if ignore_mob_drops && rotten_flesh == Some(slot.item) {
                    (0, 0)
                } else {
                    entry
                }
            })
            .collect();
        format!(
            "effects={:?}|mobs={:?}|inventory={inventory:?}|blocks={:?}",
            world.effect_snapshot(alice),
            world.natural_mob_snapshot(),
            [
                (8_i32, 63_i32, 8_i32),
                (13_i32, 63_i32, 8_i32),
                (13_i32, 64_i32, 8_i32),
                (8_i32, 65_i32, 8_i32),
            ]
            .map(|(x, y, z)| world.get_block(x, y, z))
        )
    }

    #[test]
    fn console_commands_match_in_game_slash_world_state_and_relative_origin() {
        use qexed_play_world::codec::{
            PACKET_ENTITY_EVENT, PACKET_REMOVE_ENTITIES, entity_event_payload,
            remove_entities_payload,
        };

        // 26.4.1 `LivingEntity.die` / `tickDeath` 实体事件。
        const ENTITY_EVENT_DEATH: u8 = 3;
        const ENTITY_EVENT_POOF: u8 = 60;

        let (rcon_world, alice) = setup_world_with_player();
        let (ingame_world, ingame_alice) = setup_world_with_player();
        let ctx = RconContext {
            core: CoreSdk::new(),
            hooks: HookRegistry::new(EventBus::new()),
            shared: Arc::new(KernelShared::new(".")),
            max_players: 200,
            plugins: Vec::new(),
            started: Instant::now(),
            world: Some(rcon_world.clone()),
        };

        let commands = [
            "/summon zombie ~ ~1 ~",
            "/effect give @a resistance 10 0",
            "/tp @a ~5 ~ ~",
            "/setblock ~ ~-1 ~ stone",
            "/give @a diamond 3",
            "/kill @e[type=zombie]",
        ];
        let mut summoned_zombie_id: Option<i32> = None;
        for command in commands {
            let response = ctx.dispatch(command);
            assert!(!response.starts_with("Unknown command"), "{command}: {response}");
            assert!(
                !response.contains("方块坐标无效"),
                "{command}: {response}"
            );
            if command.starts_with("/give") {
                assert!(response.contains("已给予"), "{command}: {response}");
            }
            if command.starts_with("/summon zombie") {
                let rcon_mobs = rcon_world.natural_mob_snapshot();
                assert_eq!(rcon_mobs.len(), 1, "{command}: {response}");
                // 两侧在同一条命令执行后的 mob 一致性由下方 `world_state` 比对与
                // 20 tick 死亡时序断言覆盖；此处控制台侧刚执行完，游戏内侧尚未执行。
                summoned_zombie_id = Some(rcon_mobs[0].1);
            }
            // 游戏内 `/` 的相对坐标基准是执行者位置；重置到与控制台相同的
            // CONSOLE_ORIGIN 后再执行，即可逐条比对相同基准下的世界状态。
            ingame_world.handle_inbound_for(&ingame_alice, &move_player_frame(8.5, 64.0, 8.5));
            let ingame_frames =
                ingame_world.handle_inbound_for(&ingame_alice, &chat_command_frame(command));
            // `/kill @e[type=zombie]` 的掉落物按执行者归属结算：控制台执行者无实体不入库，
            // 游戏内执行者 Alice 会拿到腐肉；比对时仅排除这一归属差异，并单独断言死亡时序。
            let ignore_mob_drops = command == "/kill @e[type=zombie]";
            assert_eq!(
                world_state(&rcon_world, &alice, ignore_mob_drops),
                world_state(&ingame_world, &ingame_alice, ignore_mob_drops),
                "world state diverged after `{command}`"
            );
            if command == "/kill @e[type=zombie]" {
                let zombie_id = summoned_zombie_id.expect("summoned zombie id");
                assert!(response.contains("已清除 1 个生物"), "{response}");
                // 26.4.1 LivingEntity.die：立即广播 event 3 并结算掉落，
                // 尸体保留 20 tick 死亡动画，不得立即 remove_entities。
                assert!(
                    ingame_frames.contains(&(
                        PACKET_ENTITY_EVENT,
                        entity_event_payload(zombie_id, ENTITY_EVENT_DEATH),
                    )),
                    "in-game `/kill` must emit entity_event(id,3)"
                );
                assert!(
                    !ingame_frames
                        .iter()
                        .any(|(packet, _)| *packet == PACKET_REMOVE_ENTITIES),
                    "26.4.1 death animation must keep the corpse for 20 ticks"
                );
                assert_eq!(rcon_world.natural_mob_snapshot().len(), 1);
                assert_eq!(ingame_world.natural_mob_snapshot().len(), 1);
                let rotten_flesh = rcon_world
                    .registry()
                    .item_id("minecraft:rotten_flesh")
                    .unwrap();
                assert!(
                    ingame_world
                        .session_snapshot(&ingame_alice)
                        .unwrap()
                        .inventory
                        .slots
                        .iter()
                        .any(|slot| slot.item == rotten_flesh && slot.count > 0),
                    "in-game `/kill` actor must receive the zombie drop"
                );
                assert!(
                    !rcon_world
                        .session_snapshot(&alice)
                        .unwrap()
                        .inventory
                        .slots
                        .iter()
                        .any(|slot| slot.item == rotten_flesh),
                    "console `/kill` has no player entity to credit the drop to"
                );
            }
            if command == "/tp @a ~5 ~ ~" {
                assert_eq!(
                    rcon_world.session_snapshot(&alice).unwrap().position,
                    ingame_world.session_snapshot(&ingame_alice).unwrap().position,
                    "`/tp @a ~5 ~ ~` must match in-game relative conversion"
                );
            }
        }

        // 相对坐标换算基准与游戏内 `/` 相同（CONSOLE_ORIGIN），且最终状态可观测。
        assert_eq!(
            rcon_world.session_snapshot(&alice).unwrap().position,
            (13.5, 64.0, 8.5)
        );
        assert_eq!(
            ingame_world.session_snapshot(&ingame_alice).unwrap().position,
            (8.5, 64.0, 8.5)
        );

        // 26.4.1 LivingEntity.tickDeath：deathTime 1..=19 保留尸体，
        // 第 20 tick 广播 event 60（POOF）并 remove_entities；控制台与游戏内 `/kill` 同步完成。
        let zombie_id = summoned_zombie_id.expect("summoned zombie id");
        for tick in 1..=20_u64 {
            let rcon_frames = rcon_world.tick_natural_mob_ai_for(&alice, tick, None);
            let ingame_frames = ingame_world.tick_natural_mob_ai_for(&ingame_alice, tick, None);
            if tick < 20 {
                for frames in [&rcon_frames, &ingame_frames] {
                    assert!(
                        !frames
                            .iter()
                            .any(|(packet, _)| *packet == PACKET_REMOVE_ENTITIES),
                        "deathTime={tick} must not remove the corpse"
                    );
                    assert!(
                        !frames.contains(&(
                            PACKET_ENTITY_EVENT,
                            entity_event_payload(zombie_id, ENTITY_EVENT_POOF),
                        )),
                        "deathTime={tick} must not emit POOF yet"
                    );
                }
                assert_eq!(rcon_world.natural_mob_snapshot().len(), 1);
                assert_eq!(ingame_world.natural_mob_snapshot().len(), 1);
            } else {
                for frames in [&rcon_frames, &ingame_frames] {
                    assert!(
                        frames.contains(&(
                            PACKET_ENTITY_EVENT,
                            entity_event_payload(zombie_id, ENTITY_EVENT_POOF),
                        )),
                        "tick 20 must broadcast event 60 (POOF)"
                    );
                    assert!(
                        frames.contains(&(
                            PACKET_REMOVE_ENTITIES,
                            remove_entities_payload(&[zombie_id]),
                        )),
                        "tick 20 must remove_entities"
                    );
                }
            }
        }
        assert!(rcon_world.natural_mob_snapshot().is_empty());
        assert!(ingame_world.natural_mob_snapshot().is_empty());
        assert_eq!(
            world_state(&rcon_world, &alice, true),
            world_state(&ingame_world, &ingame_alice, true),
            "world state diverged after 20-tick death animation"
        );
        let resistance = qexed_play_world::effects::effect_id("resistance").unwrap();
        assert_eq!(
            rcon_world.effect_snapshot(&alice),
            vec![qexed_play_world::effects::ActiveEffect {
                effect_id: resistance,
                amplifier: 0,
                remaining_ticks: 200,
            }]
        );
        let stone = rcon_world.registry().block_state_id("minecraft:stone");
        assert_eq!(rcon_world.get_block(8, 63, 8), stone);
        let diamond = rcon_world.registry().item_id("minecraft:diamond").unwrap();
        assert!(
            rcon_world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .slots
                .iter()
                .any(|slot| slot.item == diamond && slot.count == 3),
            "diamond={diamond}, inventory={:?}",
            rcon_world
                .session_snapshot(&alice)
                .unwrap()
                .inventory
                .slots
                .iter()
                .filter(|slot| slot.item == diamond)
                .collect::<Vec<_>>()
        );
    }
}
