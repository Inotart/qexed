//! 对齐 MC Java 版 Wiki 与官方 26.4.1 字节码的战斗/动画/蛋糕蜡烛/TNT 回归测试。

use super::combat::{
    CAKE_HUNGER_PER_SLICE, CAKE_MAX_BITES, CAKE_SATURATION_PER_SLICE, DAMAGE_TYPE_ARROW,
    DAMAGE_TYPE_MOB_ATTACK, DAMAGE_TYPE_PLAYER_ATTACK, DAMAGE_TYPE_PLAYER_EXPLOSION,
    ENTITY_EVENT_START_ATTACKING, ENTITY_EVENT_STOP_ATTACKING, OFFHAND_MENU_SLOT, PACKET_COOLDOWN,
    PACKET_DAMAGE_EVENT, SHIELD_ACTIVATION_TICKS, SHIELD_AXE_DISABLE_TICKS, SHIELD_BLOCK_SOUND,
    SHIELD_BREAK_SOUND, SHIELD_COOLDOWN_GROUP, SHIELD_MAX_DAMAGE, SHIELD_MIN_DAMAGE_THRESHOLD,
    SOUND_CAKE_ADD_CANDLE, SOUND_CANDLE_EXTINGUISH, SOUND_FLINT_AND_STEEL_USE,
    cake_bites_from_state, cake_state_name, candle_cake_state_for_color, candle_color_from_item,
    candle_light_level, candle_state_name, candle_state_parts, cooldown_payload,
    damage_event_payload, shield_durability_loss,
};
use super::tests_common::{TEST_LOCK, frame_count, inbound, test_world};
use super::*;
use crate::codec::PACKET_SOUND;
use crate::explosions::{
    ENTITY_PRIMED_TNT, FUSE_TICKS, PACKET_EXPLODE, PRIMED_TNT_DATA_BLOCK_STATE_ID,
    PRIMED_TNT_DATA_FUSE_ID, SOUND_GENERIC_EXPLODE, SOUND_TNT_PRIMED, TNT_DEFAULT_BLOCK_STATE_ID,
    explosion_payload,
};
use qexed_packet_id_table::{Direction, Stage, protocol_id_of_packet};

fn frames_with_payload<'a>(frames: &'a ReplyFrames, name: &'static str) -> Vec<&'a [u8]> {
    frames
        .iter()
        .filter(|(id, _)| *id == name)
        .map(|(_, payload)| payload.as_slice())
        .collect()
}

fn read_i32_be(payload: &[u8], idx: &mut usize) -> i32 {
    let v = i32::from_be_bytes(payload[*idx..*idx + 4].try_into().unwrap());
    *idx += 4;
    v
}

fn queued_frames_for(world: &PlayWorld, uuid: &Uuid) -> ReplyFrames {
    world
        .broadcasts
        .lock()
        .unwrap()
        .get(uuid)
        .map(|queue| queue.iter().flatten().cloned().collect())
        .unwrap_or_default()
}

fn read_sound_name(payload: &[u8]) -> String {
    let mut idx = 0;
    assert_eq!(read_varint(payload, &mut idx), Some(0)); // direct holder
    read_string(payload, &mut idx).unwrap()
}

fn put_survival(world: &PlayWorld, uuid: &Uuid, survival: bool) {
    let mut players = world.players.lock_shard(uuid);
    let session = players.get_mut(uuid).unwrap();
    session.game_mode = if survival {
        GameMode::Survival
    } else {
        GameMode::Creative
    };
}

fn attack_payload(entity_id: i32) -> BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, entity_id);
    inbound(SERVERBOUND_ATTACK, &body)
}

fn spawn_duo(world: &PlayWorld) -> (Uuid, Uuid, i32, i32) {
    let alice = Uuid::from_u128(9101);
    let bob = Uuid::from_u128(9102);
    world.spawn_frames_for(&alice, "Alice");
    world.spawn_frames_for(&bob, "Bob");
    let alice_id = world.player_entity_id(&alice);
    let bob_id = world.player_entity_id(&bob);
    assert_ne!(alice_id, bob_id);
    (alice, bob, alice_id, bob_id)
}

#[test]
fn shield_blocks_frontal_arrow_and_emits_damage_event_when_unshielded() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let (alice, bob, _, _) = spawn_duo(&world);
    put_survival(&world, &alice, true);
    put_survival(&world, &bob, true);
    {
        let mut players = world.players.lock_shard(&alice);
        let s = players.get_mut(&alice).unwrap();
        s.position = (8.5, 64.0, 8.5);
        s.yaw = 0.0;
    }
    let shield = world.registry.item_id("minecraft:shield").unwrap();
    world.set_offhand_stack(&alice, ItemStack::new(shield, 1));
    world.begin_shield_use(&alice);
    world.world_tick.store(5, Ordering::Relaxed);

    // 正前方箭：Arrow 伤害 6.0 → 官方 floor(1+6)=7 耐久损失、免伤、无 damage_event。
    let id = world.projectiles.allocate_id();
    let mut arrow = Projectile::launch(
        id,
        bob,
        OVERWORLD,
        ProjectileKind::Arrow,
        8.5,
        65.0,
        9.2,
        180.0,
        0.0,
    );
    arrow.vx = 0.0;
    arrow.vy = 0.0;
    arrow.vz = -0.6;
    world.projectiles.insert(arrow);
    let frames = world.tick_projectiles_for(&alice, 6);
    assert!(frames_with_payload(&frames, PACKET_DAMAGE_EVENT).is_empty());
    assert_eq!(world.offhand_stack(&alice).damage, Some(7));
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .survival
            .health,
        20.0
    );
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SHIELD_BLOCK_SOUND)
    );

    // 撤掉盾牌后同一箭造成 6 点伤害并广播 damage_event（arrow=0, direct=箭实体 ID）。
    world.clear_shield_state_for(&alice);
    world.world_tick.store(7, Ordering::Relaxed);
    let id2 = world.projectiles.allocate_id();
    let mut arrow2 = Projectile::launch(
        id2,
        bob,
        OVERWORLD,
        ProjectileKind::Arrow,
        8.5,
        65.0,
        9.2,
        180.0,
        0.0,
    );
    arrow2.vx = 0.0;
    arrow2.vy = 0.0;
    arrow2.vz = -0.6;
    world.projectiles.insert(arrow2);
    let frames = world.tick_projectiles_for(&alice, 8);
    let events = frames_with_payload(&frames, PACKET_DAMAGE_EVENT);
    assert_eq!(events.len(), 1);
    let mut idx = 0;
    assert_eq!(
        read_varint(events[0], &mut idx),
        Some(world.player_entity_id(&alice))
    );
    assert_eq!(read_varint(events[0], &mut idx), Some(DAMAGE_TYPE_ARROW));
    assert_eq!(
        read_varint(events[0], &mut idx),
        Some(world.player_entity_id(&bob) + 1)
    );
    assert_eq!(read_varint(events[0], &mut idx), Some(id2 + 1));
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .survival
            .health,
        14.0
    );
}

#[test]
fn shield_activation_5_ticks_frontal_block_and_ceil_durability() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let (alice, bob, alice_id, bob_id) = spawn_duo(&world);
    let shield = world.registry.item_id("minecraft:shield").unwrap();
    let diamond_sword = world.registry.item_id("minecraft:diamond_sword").unwrap();

    // Alice 面向 +Z，Bob 站在 Alice 前方 2 格；副手持盾。
    {
        let mut players = world.players.lock_shard(&alice);
        let session = players.get_mut(&alice).unwrap();
        session.game_mode = GameMode::Survival;
        session.position = (8.5, 64.0, 8.5);
        session.yaw = 0.0;
    }
    world.set_offhand_stack(&alice, ItemStack::new(shield, 1));
    {
        let mut players = world.players.lock_shard(&bob);
        let session = players.get_mut(&bob).unwrap();
        session.game_mode = GameMode::Survival;
        session.position = (8.5, 64.0, 10.5);
        session.inventory.set(0, ItemStack::new(diamond_sword, 1));
        session.inventory.selected = 0;
    }

    // 5 tick 激活延迟：前 5 tick 每次仍吃满 8 点伤害（钻石剑 1 + 7）。
    world.begin_shield_use(&alice);
    for tick in 0..SHIELD_ACTIVATION_TICKS {
        // 重置血量以逐次验证单次满额伤害，避免 3 次即死亡。
        {
            let mut players = world.players.lock_shard(&alice);
            players.get_mut(&alice).unwrap().survival.health = 20.0;
        }
        world.world_tick.store(tick, Ordering::Relaxed);
        let frames = world.handle_inbound_for(&bob, &attack_payload(alice_id));
        assert!(!frames_with_payload(&frames, PACKET_DAMAGE_EVENT).is_empty());
        assert_eq!(
            world
                .players
                .lock_shard(&alice)
                .get(&alice)
                .unwrap()
                .survival
                .health,
            12.0
        );
        assert_eq!(
            world.offhand_stack(&alice).damage,
            None,
            "激活前不应消耗盾牌耐久"
        );
    }
    {
        let mut players = world.players.lock_shard(&alice);
        players.get_mut(&alice).unwrap().survival.health = 20.0;
    }

    // 第 5 tick 起正面格挡：不掉血、无 damage_event、盾耐久 -floor(1+8)=9、发格挡音效与槽位同步。
    world
        .world_tick
        .store(SHIELD_ACTIVATION_TICKS, Ordering::Relaxed);
    let frames = world.handle_inbound_for(&bob, &attack_payload(alice_id));
    let health_before = world
        .players
        .lock_shard(&alice)
        .get(&alice)
        .unwrap()
        .survival
        .health;
    assert_eq!(health_before, 20.0);
    assert!(frames_with_payload(&frames, PACKET_DAMAGE_EVENT).is_empty());
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SHIELD_BLOCK_SOUND)
    );
    let queued = queued_frames_for(&world, &alice);
    let slots = frames_with_payload(&queued, PACKET_CONTAINER_SET_SLOT);
    assert_eq!(slots.len(), 1);
    let mut idx = 0;
    assert_eq!(read_varint(slots[0], &mut idx), Some(0)); // containerId
    assert_eq!(read_varint(slots[0], &mut idx), Some(0)); // stateId
    assert_eq!(read_i16_be(slots[0], &mut idx), Some(OFFHAND_MENU_SLOT));
    assert_eq!(read_varint(slots[0], &mut idx), Some(1)); // count
    assert_eq!(
        read_varint(slots[0], &mut idx),
        Some(world.registry.item_id("minecraft:shield").unwrap() as i32)
    );
    assert_eq!(read_varint(slots[0], &mut idx), Some(1)); // addedComponents
    assert_eq!(read_varint(slots[0], &mut idx), Some(0)); // removedComponents
    assert_eq!(
        read_varint(slots[0], &mut idx),
        Some(crate::codec::COMPONENT_DAMAGE)
    );
    assert_eq!(read_varint(slots[0], &mut idx), Some(9)); // 26.4.1 floor(1+8.0)
    assert_eq!(slots[0].len(), idx);
    assert_eq!(world.offhand_stack(&alice).damage, Some(9));

    // 背后攻击不可格挡，且发出 damage_event（source = Bob）。
    {
        let mut players = world.players.lock_shard(&bob);
        players.get_mut(&bob).unwrap().position = (8.5, 64.0, 6.5);
    }
    let frames = world.handle_inbound_for(&bob, &attack_payload(alice_id));
    let events = frames_with_payload(&frames, PACKET_DAMAGE_EVENT);
    assert_eq!(events.len(), 1);
    let mut idx = 0;
    assert_eq!(read_varint(events[0], &mut idx), Some(alice_id));
    assert_eq!(
        read_varint(events[0], &mut idx),
        Some(DAMAGE_TYPE_PLAYER_ATTACK)
    );
    assert_eq!(read_varint(events[0], &mut idx), Some(bob_id + 1));
    assert_eq!(read_varint(events[0], &mut idx), Some(bob_id + 1));
    let sounds: Vec<String> = frames_with_payload(&frames, PACKET_SOUND)
        .iter()
        .map(|p| read_sound_name(p))
        .collect();
    assert!(sounds.iter().any(|s| s == "minecraft:entity.player.attack.strong"));
    assert!(sounds.iter().any(|s| s == "minecraft:entity.player.hurt"));
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .survival
            .health,
        health_before - 8.0
    );
    assert_eq!(world.offhand_stack(&alice).damage, Some(9)); // 背后攻击不消耗盾耐久
}

#[test]
fn shield_axe_disables_for_100_ticks_and_durability_threshold_is_3() {
    let _guard = TEST_LOCK.lock().unwrap();
    assert_eq!(SHIELD_MIN_DAMAGE_THRESHOLD, 3.0);
    assert_eq!(shield_durability_loss(2.99), 0);
    assert_eq!(shield_durability_loss(3.0), 4); // 26.4.1 floor(1+3.0)
    assert_eq!(shield_durability_loss(3.2), 4); // floor(1+3.2)
    assert_eq!(shield_durability_loss(7.0), 8); // floor(1+7.0)
    assert_eq!(SHIELD_MAX_DAMAGE, 336);

    let world = test_world(Menus::default());
    let (alice, bob, alice_id, _) = spawn_duo(&world);
    let shield = world.registry.item_id("minecraft:shield").unwrap();
    let axe = world.registry.item_id("minecraft:iron_axe").unwrap();
    put_survival(&world, &alice, true);
    put_survival(&world, &bob, true);
    {
        let mut players = world.players.lock_shard(&alice);
        let session = players.get_mut(&alice).unwrap();
        session.position = (8.5, 64.0, 8.5);
        session.yaw = 0.0;
    }
    world.set_offhand_stack(&alice, ItemStack::new(shield, 1));
    {
        let mut players = world.players.lock_shard(&bob);
        let session = players.get_mut(&bob).unwrap();
        session.position = (8.5, 64.0, 10.0);
        session.inventory.set(0, ItemStack::new(axe, 1));
        session.inventory.selected = 0;
    }
    world.begin_shield_use(&alice);
    world.world_tick.store(5, Ordering::Relaxed);

    // 斧近战（伤害 1.0 <3）仍格挡且不扣耐久，但禁用盾牌 100 tick。
    let frames = world.handle_inbound_for(&bob, &attack_payload(alice_id));
    assert_eq!(world.offhand_stack(&alice).damage, None);
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .survival
            .health,
        20.0
    );
    let queued = queued_frames_for(&world, &alice);
    let cooldowns = frames_with_payload(&queued, PACKET_COOLDOWN);
    assert_eq!(cooldowns.len(), 1);
    assert_eq!(
        cooldowns[0],
        cooldown_payload(SHIELD_COOLDOWN_GROUP, SHIELD_AXE_DISABLE_TICKS as i32).as_slice()
    );
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SHIELD_BLOCK_SOUND)
    );

    // 冷却期内（+99 tick）正面攻击不再格挡，且无格挡音效。
    world
        .world_tick
        .store(5 + SHIELD_AXE_DISABLE_TICKS - 1, Ordering::Relaxed);
    let frames = world.handle_inbound_for(&bob, &attack_payload(alice_id));
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .survival
            .health,
        19.0
    );
    assert!(!frames_with_payload(&frames, PACKET_DAMAGE_EVENT).is_empty());
    let sounds: Vec<String> = frames_with_payload(&frames, PACKET_SOUND)
        .iter()
        .map(|p| read_sound_name(p))
        .collect();
    assert!(sounds.iter().any(|s| s == "minecraft:entity.player.attack.strong"));
    assert!(sounds.iter().any(|s| s == "minecraft:entity.player.hurt"));

    // 禁用到期（+100 tick）且再次 begin_shield_use，5 tick 后恢复格挡。
    world
        .world_tick
        .store(5 + SHIELD_AXE_DISABLE_TICKS, Ordering::Relaxed);
    world.begin_shield_use(&alice);
    world
        .world_tick
        .store(10 + SHIELD_AXE_DISABLE_TICKS, Ordering::Relaxed);
    let frames = world.handle_inbound_for(&bob, &attack_payload(alice_id));
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .survival
            .health,
        19.0
    );
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SHIELD_BLOCK_SOUND)
    );
}

#[test]
fn shield_break_at_336_durability_emits_break_sound() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let (alice, bob, alice_id, _) = spawn_duo(&world);
    let shield = world.registry.item_id("minecraft:shield").unwrap();
    let sword = world.registry.item_id("minecraft:diamond_sword").unwrap();
    put_survival(&world, &alice, true);
    put_survival(&world, &bob, true);
    {
        let mut players = world.players.lock_shard(&alice);
        let s = players.get_mut(&alice).unwrap();
        s.position = (8.5, 64.0, 8.5);
        s.yaw = 0.0;
    }
    let mut stack = ItemStack::new(shield, 1);
    stack.damage = Some(SHIELD_MAX_DAMAGE - 8);
    world.set_offhand_stack(&alice, stack);
    {
        let mut players = world.players.lock_shard(&bob);
        let s = players.get_mut(&bob).unwrap();
        s.position = (8.5, 64.0, 10.0);
        s.inventory.set(0, ItemStack::new(sword, 1));
        s.inventory.selected = 0;
    }
    world.begin_shield_use(&alice);
    world.world_tick.store(5, Ordering::Relaxed);
    let frames = world.handle_inbound_for(&bob, &attack_payload(alice_id));
    assert!(world.offhand_stack(&alice).is_empty());
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SHIELD_BREAK_SOUND)
    );
}

#[test]
fn damage_event_and_cooldown_payloads_match_official_26_4_1_layout() {
    let payload =
        damage_event_payload(42, DAMAGE_TYPE_PLAYER_ATTACK, 7, 9, Some((1.5, 64.0, -2.5)));
    let mut idx = 0;
    assert_eq!(read_varint(&payload, &mut idx), Some(42));
    assert_eq!(read_varint(&payload, &mut idx), Some(34));
    assert_eq!(read_varint(&payload, &mut idx), Some(8)); // cause + 1
    assert_eq!(read_varint(&payload, &mut idx), Some(10)); // direct + 1
    assert_eq!(payload[idx], 1);
    idx += 1;
    assert_eq!(
        f64::from_bits(u64::from_be_bytes(
            payload[idx..idx + 8].try_into().unwrap()
        )),
        1.5
    );
    idx += 8;
    assert_eq!(
        f64::from_bits(u64::from_be_bytes(
            payload[idx..idx + 8].try_into().unwrap()
        )),
        64.0
    );
    idx += 8;
    assert_eq!(
        f64::from_bits(u64::from_be_bytes(
            payload[idx..idx + 8].try_into().unwrap()
        )),
        -2.5
    );
    idx += 8;
    assert_eq!(payload.len(), idx);
    let absent = damage_event_payload(42, DAMAGE_TYPE_ARROW, -1, -1, None);
    assert_eq!(&absent[4..], &[0]);

    let cooldown = cooldown_payload(SHIELD_COOLDOWN_GROUP, 100);
    let mut idx = 0;
    assert_eq!(
        read_string(&cooldown, &mut idx).as_deref(),
        Some("minecraft:shield")
    );
    assert_eq!(read_varint(&cooldown, &mut idx), Some(100));
    assert_eq!(cooldown.len(), idx);

    assert_eq!(
        protocol_id_of_packet(
            779,
            Stage::Play,
            Direction::Clientbound,
            PACKET_DAMAGE_EVENT
        ),
        Some(26)
    );
    assert_eq!(
        protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, PACKET_COOLDOWN),
        Some(23)
    );
    assert_eq!(
        protocol_id_of_packet(
            779,
            Stage::Play,
            Direction::Clientbound,
            PACKET_ENTITY_EVENT
        ),
        Some(35)
    );
    assert_eq!(ENTITY_EVENT_START_ATTACKING, 4);
    assert_eq!(ENTITY_EVENT_STOP_ATTACKING, 5);
    let entity_event = entity_event_payload(0x1234_5678, ENTITY_EVENT_START_ATTACKING);
    assert_eq!(entity_event.len(), 5);
    assert_eq!(read_i32_be(&entity_event, &mut 0), 0x1234_5678);
    assert_eq!(entity_event[4], 4);
}

#[test]
fn mob_attack_emits_start_and_stop_attacking_with_damage_event() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let (alice, _, _, _) = spawn_duo(&world);
    put_survival(&world, &alice, true);
    {
        let mut players = world.players.lock_shard(&alice);
        let s = players.get_mut(&alice).unwrap();
        s.position = (8.5, 64.0, 8.5);
        s.yaw = 0.0;
    }
    // 僵尸：近战 3.0 伤害，原版斧/僵尸近战会禁用盾牌
    let mob_id = 0x5000_0100;
    let mob = spawning::NaturalMob {
        entity_id: mob_id,
        uuid: spawning::NaturalMobStore::stable_uuid(mob_id),
        dimension: OVERWORLD.to_string(),
        entity_type: spawning::ENTITY_ZOMBIE,
        hostile: true,
        x: 8.5,
        y: 64.0,
        z: 9.5,
        yaw: 180.0,
        pitch: 0.0,
        health: 20.0,
        max_health: 20.0,
        bucket: 0,
    };
    world.natural_mobs.insert(mob);

    let start_frames = world.tick_natural_mob_ai_for(&alice, 20, None);
    let events = frames_with_payload(&start_frames, PACKET_ENTITY_EVENT);
    assert!(
        events
            .iter()
            .any(|p| p.len() == 5 && read_i32_be(p, &mut 0) == mob_id && p[4] == 4)
    );
    let damages = frames_with_payload(&start_frames, PACKET_DAMAGE_EVENT);
    // 26.4.1 LivingEntity.hurtServer 对所有实际扣血均广播 damage_event：
    // 白天露天僵尸在 tick 20 自身受 on_fire 阳光灼烧，同时近战命中玩家（mob_attack）。
    // 二者属于不同受击实体的合法事件；这里精确校验玩家承受的 mob_attack 不重复。
    let player_entity_id = world.player_entity_id(&alice);
    let player_damages: Vec<&[u8]> = damages
        .iter()
        .copied()
        .filter(|p| {
            let mut idx = 0;
            read_varint(p, &mut idx) == Some(player_entity_id)
                && read_varint(p, &mut idx) == Some(DAMAGE_TYPE_MOB_ATTACK)
        })
        .collect();
    assert_eq!(player_damages.len(), 1);
    let mut idx = 0;
    assert_eq!(
        read_varint(player_damages[0], &mut idx),
        Some(player_entity_id)
    );
    assert_eq!(
        read_varint(player_damages[0], &mut idx),
        Some(DAMAGE_TYPE_MOB_ATTACK)
    );
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .survival
            .health,
        17.0
    );

    let stop_frames = world.tick_natural_mob_ai_for(&alice, 25, None);
    let events = frames_with_payload(&stop_frames, PACKET_ENTITY_EVENT);
    assert!(
        events
            .iter()
            .any(|p| p.len() == 5 && read_i32_be(p, &mut 0) == mob_id && p[4] == 5)
    );
}

#[test]
fn cake_seven_slices_restore_2_hunger_each_and_last_bite_removes_block() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let (alice, _, _, _) = spawn_duo(&world);
    put_survival(&world, &alice, true);
    {
        let mut players = world.players.lock_shard(&alice);
        let s = players.get_mut(&alice).unwrap();
        s.survival.food = 4;
        s.survival.saturation = 0.0;
    }
    let pos = (8, 64, 8);
    let cake0 = world.registry.block_state_id(cake_state_name(0)).unwrap();
    world.set_block_in(OVERWORLD, pos.0, pos.1, pos.2, cake0);
    assert_eq!(
        cake_bites_from_state(cake_state_name(6)),
        Some(CAKE_MAX_BITES)
    );
    assert_eq!(
        cake_bites_from_state("minecraft:candle_cake[lit=false]"),
        None
    );

    for bite in 1..=7 {
        let frames = world
            .handle_cake_or_candle_use_item_on(&alice, OVERWORLD, pos, 0.25, bite, "main_hand")
            .unwrap();
        assert_eq!(frame_count(&frames, PACKET_BLOCK_CHANGED_ACK), 1);
        // 原版 Java 吃蛋糕无音效。
        assert_eq!(frame_count(&frames, PACKET_SOUND), 0);
        let expected_food =
            (4 + bite * CAKE_HUNGER_PER_SLICE).min(crate::player::MAX_FOOD);
        let session = world.players.lock_shard(&alice);
        let s = session.get(&alice).unwrap();
        assert_eq!(s.survival.food, expected_food);
        if bite < 7 {
            let expected_name = cake_state_name(bite as u32);
            assert_eq!(
                world
                    .registry
                    .block_state_name(world.get_block_in(OVERWORLD, pos.0, pos.1, pos.2).unwrap()),
                Some(expected_name)
            );
        } else {
            assert_eq!(
                world.get_block_in(OVERWORLD, pos.0, pos.1, pos.2),
                Some(u32::from(AIR_STATE_ID))
            );
        }
        drop(session);
    }
    let sat = world
        .players
        .lock_shard(&alice)
        .get(&alice)
        .unwrap()
        .survival
        .saturation;
    assert!((sat - 7.0 * CAKE_SATURATION_PER_SLICE).abs() < 1e-5);
}

#[test]
fn candle_on_cake_lighting_extinguishing_and_standalone_candles() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let (alice, _, _, _) = spawn_duo(&world);
    put_survival(&world, &alice, true);
    let pos = (8, 64, 8);
    let cake0 = world
        .registry
        .block_state_id("minecraft:cake[bites=0]")
        .unwrap();
    let candle_id = world.registry.item_id("minecraft:candle").unwrap();
    let flint_id = world.registry.item_id("minecraft:flint_and_steel").unwrap();
    assert_eq!(candle_color_from_item("minecraft:red_candle"), Some("red"));
    assert_eq!(candle_color_from_item("minecraft:candle"), Some(""));
    assert_eq!(
        candle_cake_state_for_color(Some(""), false),
        Some("minecraft:candle_cake[lit=false]")
    );
    assert_eq!(candle_light_level(4, true), 12);
    assert_eq!(candle_light_level(4, false), 0);
    assert_eq!(
        candle_state_parts("minecraft:red_candle[candles=3,lit=true,waterlogged=false]"),
        Some(("red", 3, true, false))
    );

    world.set_block_in(OVERWORLD, pos.0, pos.1, pos.2, cake0);
    {
        let mut players = world.players.lock_shard(&alice);
        let s = players.get_mut(&alice).unwrap();
        s.inventory.set(0, ItemStack::new(candle_id, 3));
        s.inventory.selected = 0;
    }
    let frames = world
        .handle_cake_or_candle_use_item_on(&alice, OVERWORLD, pos, 0.25, 1, "main_hand")
        .unwrap();
    assert_eq!(
        world
            .registry
            .block_state_name(world.get_block_in(OVERWORLD, 8, 64, 8).unwrap()),
        Some("minecraft:candle_cake[lit=false]")
    );
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .inventory
            .selected_stack()
            .count,
        2
    );
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SOUND_CAKE_ADD_CANDLE)
    );

    // 打火石点亮蜡烛蛋糕，消耗 1 点打火石耐久。
    {
        let mut players = world.players.lock_shard(&alice);
        let s = players.get_mut(&alice).unwrap();
        s.inventory.set(0, ItemStack::new(flint_id, 1));
    }
    let frames = world
        .handle_cake_or_candle_use_item_on(&alice, OVERWORLD, pos, 0.25, 2, "main_hand")
        .unwrap();
    assert_eq!(
        world
            .registry
            .block_state_name(world.get_block_in(OVERWORLD, 8, 64, 8).unwrap()),
        Some("minecraft:candle_cake[lit=true]")
    );
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .inventory
            .selected_stack()
            .damage,
        Some(1)
    );
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SOUND_FLINT_AND_STEEL_USE)
    );

    // 空手点蜡烛上半部（hit_y > 0.5）熄灭。
    {
        let mut players = world.players.lock_shard(&alice);
        players
            .get_mut(&alice)
            .unwrap()
            .inventory
            .set(0, ItemStack::empty());
    }
    let frames = world
        .handle_cake_or_candle_use_item_on(&alice, OVERWORLD, pos, 0.75, 3, "main_hand")
        .unwrap();
    assert_eq!(
        world
            .registry
            .block_state_name(world.get_block_in(OVERWORLD, 8, 64, 8).unwrap()),
        Some("minecraft:candle_cake[lit=false]")
    );
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SOUND_CANDLE_EXTINGUISH)
    );

    // 吃带蜡烛蛋糕：方块移除且返还蜡烛物品。
    let frames = world
        .handle_cake_or_candle_use_item_on(&alice, OVERWORLD, pos, 0.25, 4, "main_hand")
        .unwrap();
    assert_eq!(
        world.get_block_in(OVERWORLD, 8, 64, 8),
        Some(u32::from(AIR_STATE_ID))
    );
    assert!(!frames_with_payload(&frames, PACKET_BLOCK_UPDATE).is_empty());

    // 独立蜡烛 candles=1..4 递增。
    let candle1 = world
        .registry
        .block_state_id(&candle_state_name("", 1, false, false))
        .unwrap();
    world.set_block_in(OVERWORLD, 8, 64, 8, candle1);
    {
        let mut players = world.players.lock_shard(&alice);
        let s = players.get_mut(&alice).unwrap();
        s.inventory.set(0, ItemStack::new(candle_id, 4));
    }
    for count in 2..=4 {
        world
            .handle_cake_or_candle_use_item_on(
                &alice,
                OVERWORLD,
                pos,
                0.25,
                10 + count,
                "main_hand",
            )
            .unwrap();
        assert_eq!(
            world
                .registry
                .block_state_name(world.get_block_in(OVERWORLD, 8, 64, 8).unwrap()),
            Some(candle_state_name("", count as u32, false, false).as_str())
        );
    }
    assert_eq!(
        world
            .players
            .lock_shard(&alice)
            .get(&alice)
            .unwrap()
            .inventory
            .selected_stack()
            .count,
        1
    );
}

#[test]
fn primed_tnt_entity_replaces_block_with_80_tick_fuse_and_explosion_frames() {
    let _guard = TEST_LOCK.lock().unwrap();
    let world = test_world(Menus::default());
    let (alice, _, _, _) = spawn_duo(&world);
    put_survival(&world, &alice, true);
    {
        let mut players = world.players.lock_shard(&alice);
        players.get_mut(&alice).unwrap().position = (8.5, 64.0, 20.5);
    }
    let tnt = world
        .registry
        .block_state_id("minecraft:tnt[unstable=false]")
        .unwrap();
    let stone = world.registry.block_state_id("minecraft:stone").unwrap();
    world.set_block_in(OVERWORLD, 8, 64, 8, tnt);
    for x in 4..=12 {
        for z in 4..=12 {
            world.set_block_in(OVERWORLD, x, 63, z, stone);
        }
    }

    let frames = world.prime_tnt_for(&alice, OVERWORLD, 8, 64, 8);
    assert_eq!(
        world.get_block_in(OVERWORLD, 8, 64, 8),
        Some(u32::from(AIR_STATE_ID))
    );
    assert_eq!(frame_count(&frames, PACKET_BLOCK_UPDATE), 1);
    let add = frames_with_payload(&frames, PACKET_ADD_ENTITY);
    assert_eq!(add.len(), 1);
    let mut idx = 0;
    let entity_id = read_varint(add[0], &mut idx).unwrap();
    idx += 16; // uuid
    assert_eq!(read_varint(add[0], &mut idx), Some(ENTITY_PRIMED_TNT));
    assert_eq!(
        f64::from_bits(u64::from_be_bytes(add[0][idx..idx + 8].try_into().unwrap())),
        8.5
    );
    idx += 8;
    assert_eq!(
        f64::from_bits(u64::from_be_bytes(add[0][idx..idx + 8].try_into().unwrap())),
        64.5
    );
    let data = frames_with_payload(&frames, PACKET_SET_ENTITY_DATA);
    assert_eq!(data.len(), 1);
    let mut idx = 0;
    assert_eq!(read_varint(data[0], &mut idx), Some(entity_id));
    assert_eq!(read_u8(data[0], &mut idx), Some(PRIMED_TNT_DATA_FUSE_ID));
    assert_eq!(read_varint(data[0], &mut idx), Some(1)); // ENTITY_DATA_INT
    assert_eq!(read_varint(data[0], &mut idx), Some(FUSE_TICKS as i32));
    assert_eq!(
        read_u8(data[0], &mut idx),
        Some(PRIMED_TNT_DATA_BLOCK_STATE_ID)
    );
    assert_eq!(read_varint(data[0], &mut idx), Some(14)); // BLOCK_STATE
    assert_eq!(
        read_varint(data[0], &mut idx),
        Some(TNT_DEFAULT_BLOCK_STATE_ID as i32)
    );
    assert_eq!(read_u8(data[0], &mut idx), Some(0xff));
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SOUND_TNT_PRIMED)
    );

    // 1..79 tick：每 tick 精确同步递减的 fuse，未爆炸。
    for tick in 1..FUSE_TICKS {
        let frames = world.tick_tnt_fuses_for(&alice, tick);
        assert!(frames_with_payload(&frames, PACKET_EXPLODE).is_empty());
        let data = frames_with_payload(&frames, PACKET_SET_ENTITY_DATA);
        assert_eq!(data.len(), 1);
        let mut idx = 0;
        assert_eq!(read_varint(data[0], &mut idx), Some(entity_id));
        assert_eq!(read_u8(data[0], &mut idx), Some(PRIMED_TNT_DATA_FUSE_ID));
        assert_eq!(read_varint(data[0], &mut idx), Some(1)); // ENTITY_DATA_INT
        assert_eq!(
            read_varint(data[0], &mut idx),
            Some((FUSE_TICKS - tick) as i32)
        );
    }

    // 第 80 tick：移除实体、发 explode（中心 Y=64.5625）+ 音效，破坏周围方块。
    let frames = world.tick_tnt_fuses_for(&alice, FUSE_TICKS);
    assert_eq!(frame_count(&frames, PACKET_REMOVE_ENTITIES), 1);
    assert_eq!(frame_count(&frames, PACKET_EXPLODE), 1);
    assert!(
        frames_with_payload(&frames, PACKET_SOUND)
            .iter()
            .any(|p| read_sound_name(p) == SOUND_GENERIC_EXPLODE)
    );
    let explode = frames_with_payload(&frames, PACKET_EXPLODE)[0];
    let mut idx = 0;
    assert_eq!(
        f64::from_bits(u64::from_be_bytes(
            explode[idx..idx + 8].try_into().unwrap()
        )),
        8.5
    );
    idx += 8;
    assert_eq!(
        f64::from_bits(u64::from_be_bytes(
            explode[idx..idx + 8].try_into().unwrap()
        )),
        64.5625
    );
    idx += 8;
    assert_eq!(
        f64::from_bits(u64::from_be_bytes(
            explode[idx..idx + 8].try_into().unwrap()
        )),
        8.5
    );
    idx += 8;
    assert_eq!(
        f32::from_bits(u32::from_be_bytes(
            explode[idx..idx + 4].try_into().unwrap()
        )),
        3.4
    );
    idx += 4;
    let block_count = read_i32_be(explode, &mut idx);
    assert_eq!(
        explode,
        explosion_payload(8, 64, 8, 3.4, block_count).as_slice()
    );
    assert_eq!(
        block_count as usize,
        frame_count(&frames, PACKET_BLOCK_UPDATE)
    );
    assert_eq!(
        world.get_block_in(OVERWORLD, 9, 63, 8),
        Some(u32::from(AIR_STATE_ID))
    );
    assert_eq!(world.get_block_in(OVERWORLD, 5, 63, 5), Some(stone));
    assert_eq!(
        protocol_id_of_packet(779, Stage::Play, Direction::Clientbound, PACKET_EXPLODE),
        Some(37)
    );
    assert_eq!(DAMAGE_TYPE_PLAYER_EXPLOSION, 35);
}
