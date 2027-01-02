//! 测试世界编辑器模式（标准 MC 客户端进服 + 调试棒 + `/testworld_export` 导出 .rs）。

use qexed_play_world::codec::{
    write_string, write_varint, SERVERBOUND_CHAT_COMMAND, SERVERBOUND_PLAYER_ACTION,
};
use qexed_play_world::micro_plugins::MicroPluginSet;
use qexed_play_world::micro_world::MicroWorld;

fn debug_stick_id(world: &MicroWorld) -> u32 {
    world.world().registry().item_id("minecraft:debug_stick").unwrap()
}

fn use_item_on_frame(sequence: i32) -> bytes::BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0);
    body.extend_from_slice(
        &qexed_play_world::codec::pack_block_pos(8, 64, 8).to_be_bytes(),
    );
    body.push(1); // UP
    for v in [0.5_f32, 1.0, 0.5] {
        body.extend_from_slice(&v.to_bits().to_be_bytes());
    }
    body.push(0);
    body.push(0);
    write_varint(&mut body, sequence);
    let mut frame = Vec::new();
    write_varint(&mut frame, qexed_play_world::codec::SERVERBOUND_USE_ITEM_ON);
    frame.extend_from_slice(&body);
    bytes::BytesMut::from(&frame[..])
}

fn attack_block_frame(sequence: i32) -> bytes::BytesMut {
    let mut body = Vec::new();
    write_varint(&mut body, 0); // START_DESTROY_BLOCK
    body.extend_from_slice(
        &qexed_play_world::codec::pack_block_pos(8, 64, 8).to_be_bytes(),
    );
    body.push(1);
    write_varint(&mut body, sequence);
    let mut frame = Vec::new();
    write_varint(&mut frame, SERVERBOUND_PLAYER_ACTION);
    frame.extend_from_slice(&body);
    bytes::BytesMut::from(&frame[..])
}

#[test]
fn debug_stick_cycles_property_value_and_export_writes_rs() {
    let world = MicroWorld::with_plugins(MicroPluginSet::all());
    world.world().set_test_world_editor_mode_for_tests(true);
    world.load_chunk(0, 0);
    assert!(world.set_block(8, 63, 8, "minecraft:stone"));
    assert!(world.set_block(8, 64, 8, "minecraft:oak_stairs[facing=north,half=bottom,shape=straight,waterlogged=false]"));

    // 发创造槽位包，将调试棒放到主玩家选中槽。
    let mut slot = Vec::new();
    slot.extend_from_slice(&36_i16.to_be_bytes());
    write_varint(&mut slot, 1);
    write_varint(&mut slot, debug_stick_id(&world) as i32);
    write_varint(&mut slot, 0);
    write_varint(&mut slot, 0);
    let mut creative = Vec::new();
    write_varint(&mut creative, qexed_play_world::codec::SERVERBOUND_SET_CREATIVE_MODE_SLOT);
    creative.extend_from_slice(&slot);
    world.world().handle_inbound_for(world.player(), &bytes::BytesMut::from(&creative[..]));

    assert_eq!(
        world.world().session_snapshot(world.player()).unwrap().inventory.selected_stack().item,
        debug_stick_id(&world),
        "creative slot must hold debug stick"
    );
    // 右键：循环属性键值，产生 block_update + ack。
    let frames = world.world().handle_inbound_for(world.player(), &use_item_on_frame(1));
    assert!(frames.iter().any(|(n, _)| *n == qexed_play_world::codec::PACKET_BLOCK_UPDATE));
    assert!(frames.iter().any(|(n, _)| *n == qexed_play_world::codec::PACKET_BLOCK_CHANGED_ACK));
    let after = world.block(8, 64, 8).unwrap();
    assert!(after.starts_with("minecraft:oak_stairs"), "debug stick must keep block type: {after}");

    // 左键：切换选中属性键，返回调试棒提示。
    let hit = world.world().handle_inbound_for(world.player(), &attack_block_frame(2));
    assert!(hit.iter().any(|(n, _)| *n == qexed_play_world::codec::PACKET_SYSTEM_CHAT));
    assert_eq!(world.block(8, 63, 8).as_deref(), Some("minecraft:stone"), "debug stick must not break block");

    // 指令导出为 .rs 结构文件。
    let dir = std::env::temp_dir().join(format!(
        "qexed_editor_export_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    // 单测试二进制内无并发 env 访问。
    unsafe { std::env::set_var("QEXED_TEST_WORLD_EXPORT_DIR", &dir) };
    let mut cmd = Vec::new();
    write_string(&mut cmd, "/testworld_export clock 8 63 8 8 64 8");
    let mut chat = Vec::new();
    write_varint(&mut chat, SERVERBOUND_CHAT_COMMAND);
    chat.extend_from_slice(&cmd);
    let export = world.world().handle_inbound_for(world.player(), &bytes::BytesMut::from(&chat[..]));
    unsafe { std::env::remove_var("QEXED_TEST_WORLD_EXPORT_DIR") };
    let text = export
        .iter()
        .filter(|(n, _)| *n == qexed_play_world::codec::PACKET_SYSTEM_CHAT)
        .map(|(_, p)| String::from_utf8_lossy(p).to_string())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("已导出"), "export command response: {text}");
    let generated = std::fs::read_to_string(dir.join("clock.rs")).expect("exported .rs");
    assert!(generated.contains("pub fn apply(mut set_block"));
    assert!(generated.contains("minecraft:stone"));
    let _ = std::fs::remove_dir_all(&dir);
}
