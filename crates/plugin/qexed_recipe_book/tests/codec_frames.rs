//! 26.4.1（779）配方之书四类帧的严格往返与畸形拒绝测试。

use qexed_packet_id_table::{Direction, Stage, protocol_id_of_packet};
use qexed_recipe_book::codec::*;

fn sample_update_recipes() -> UpdateRecipes {
    UpdateRecipes {
        item_sets: vec![
            ItemSetEntry {
                key: "minecraft:furnace_input".to_string(),
                items: vec![1, 2, 3],
            },
            ItemSetEntry {
                key: "minecraft:blast_furnace_input".to_string(),
                items: vec![4, 5],
            },
        ],
        stonecutter_recipes: vec![
            StonecutterSelectableEntry {
                input: HolderSet::Tag("minecraft:stone".to_string()),
                option_display: SlotDisplay::Item(42),
            },
            StonecutterSelectableEntry {
                input: HolderSet::Direct(vec![7, 8]),
                option_display: SlotDisplay::ItemStack { item: 43, count: 2 },
            },
        ],
    }
}

fn sample_add() -> RecipeBookAdd {
    RecipeBookAdd {
        entries: vec![
            RecipeBookAddEntry {
                contents: RecipeDisplayEntry {
                    id: 0,
                    display: RecipeDisplay::Shapeless {
                        ingredients: vec![
                            SlotDisplay::Item(10),
                            SlotDisplay::Tag(HolderSet::Tag("minecraft:planks".to_string())),
                        ],
                        result: SlotDisplay::ItemStack { item: 11, count: 4 },
                        station: SlotDisplay::Empty,
                    },
                    group: None,
                    category: CATEGORY_CRAFTING_BUILDING_BLOCKS,
                    crafting_requirements: Some(vec![
                        HolderSet::Direct(vec![10]),
                        HolderSet::Tag("minecraft:planks".to_string()),
                    ]),
                },
                flags: 0,
            },
            RecipeBookAddEntry {
                contents: RecipeDisplayEntry {
                    id: 1,
                    display: RecipeDisplay::Shaped {
                        width: 3,
                        height: 2,
                        ingredients: vec![
                            SlotDisplay::Item(12),
                            SlotDisplay::Empty,
                            SlotDisplay::Item(12),
                            SlotDisplay::Empty,
                            SlotDisplay::Tag(HolderSet::Direct(vec![13, 14])),
                            SlotDisplay::Empty,
                        ],
                        result: SlotDisplay::ItemStack { item: 15, count: 1 },
                        station: SlotDisplay::Item(16),
                    },
                    group: Some(2),
                    category: CATEGORY_CRAFTING_EQUIPMENT,
                    crafting_requirements: None,
                },
                flags: FLAG_NOTIFICATION | FLAG_HIGHLIGHT,
            },
            RecipeBookAddEntry {
                contents: RecipeDisplayEntry {
                    id: 2,
                    display: RecipeDisplay::Furnace {
                        ingredient: SlotDisplay::Item(20),
                        fuel: SlotDisplay::AnyFuel,
                        result: SlotDisplay::ItemStack { item: 21, count: 1 },
                        station: SlotDisplay::Item(22),
                        duration: 200,
                        experience: 0.7,
                    },
                    group: Option::<i32>::None,
                    category: CATEGORY_FURNACE_BLOCKS,
                    crafting_requirements: Some(vec![HolderSet::Direct(vec![20])]),
                },
                flags: 0,
            },
            RecipeBookAddEntry {
                contents: RecipeDisplayEntry {
                    id: 3,
                    display: RecipeDisplay::Stonecutter {
                        input: SlotDisplay::Tag(HolderSet::Tag("minecraft:stone".to_string())),
                        result: SlotDisplay::ItemStack { item: 30, count: 1 },
                        station: SlotDisplay::Item(31),
                    },
                    group: None,
                    category: CATEGORY_STONECUTTER,
                    crafting_requirements: Some(vec![HolderSet::Tag(
                        "minecraft:stone".to_string(),
                    )]),
                },
                flags: 0,
            },
        ],
        replace: true,
    }
}

#[test]
fn protocol_ids_match_779_packet_table() {
    assert_eq!(
        protocol_id_of_packet(
            779,
            Stage::Play,
            Direction::Clientbound,
            PACKET_UPDATE_RECIPES
        ),
        Some(137)
    );
    assert_eq!(
        protocol_id_of_packet(
            779,
            Stage::Play,
            Direction::Clientbound,
            PACKET_RECIPE_BOOK_SETTINGS
        ),
        Some(78)
    );
    assert_eq!(
        protocol_id_of_packet(
            779,
            Stage::Play,
            Direction::Clientbound,
            PACKET_RECIPE_BOOK_ADD
        ),
        Some(76)
    );
    assert_eq!(
        protocol_id_of_packet(
            779,
            Stage::Play,
            Direction::Clientbound,
            PACKET_RECIPE_BOOK_REMOVE
        ),
        Some(77)
    );
    assert_eq!(
        protocol_id_of_packet(
            779,
            Stage::Play,
            Direction::Serverbound,
            SERVERBOUND_PLACE_RECIPE
        ),
        Some(39)
    );
}

#[test]
fn update_recipes_roundtrip_and_malformed_rejection() {
    let packet = sample_update_recipes();
    let bytes = encode_update_recipes(&packet);
    assert_eq!(decode_update_recipes(&bytes), Ok(packet));

    // 与 qexed_play_world::crafting::update_recipes_payload 的空书帧逐字节一致。
    assert_eq!(decode_update_recipes(&[0, 0]).unwrap().item_sets.len(), 0);
    assert_eq!(
        decode_update_recipes(&[0, 0])
            .unwrap()
            .stonecutter_recipes
            .len(),
        0
    );

    assert_eq!(decode_update_recipes(&[]), Err(CodecError::Truncated));
    assert_eq!(decode_update_recipes(&[0]), Err(CodecError::Truncated));
    assert_eq!(
        decode_update_recipes(&[0, 0, 0xAA]),
        Err(CodecError::TrailingBytes(1))
    );
    // 非法 VarInt：超过 5 字节
    assert_eq!(
        decode_update_recipes(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x00]),
        Err(CodecError::InvalidVarInt)
    );
    // 非法 VarInt：第 5 字节高位溢出 i32
    assert_eq!(
        decode_update_recipes(&[0xFF, 0xFF, 0xFF, 0xFF, 0x7F]),
        Err(CodecError::InvalidVarInt)
    );
    // 负数集合长度
    assert_eq!(
        decode_update_recipes(&[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]),
        Err(CodecError::InvalidLength(-1))
    );
    // 非法物品注册表 ID
    let mut invalid_item = vec![1, 3, b'x', 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F];
    assert!(decode_update_recipes(&invalid_item).is_err());
    invalid_item = vec![0, 1, 0, 0x4F, 0x4B];
    assert!(decode_update_recipes(&invalid_item).is_err());
    // 每个真前缀都必须被截断拒绝
    for len in 0..bytes.len() {
        assert_eq!(
            decode_update_recipes(&bytes[..len]).err(),
            Some(CodecError::Truncated),
            "prefix {len} of {} bytes",
            bytes.len()
        );
    }
}

#[test]
fn recipe_book_add_roundtrip_all_display_kinds_and_rejects_malformed() {
    let packet = sample_add();
    let bytes = encode_recipe_book_add(&packet);
    assert_eq!(decode_recipe_book_add(&bytes), Ok(packet.clone()));

    assert_eq!(decode_recipe_book_add(&[]), Err(CodecError::Truncated));
    assert_eq!(
        decode_recipe_book_add(&[0, 2]),
        Err(CodecError::OutOfRange("bool", 2))
    );
    assert_eq!(
        decode_recipe_book_add(&[0, 1, 0]),
        Err(CodecError::TrailingBytes(1))
    );
    for len in 0..bytes.len() {
        assert_eq!(
            decode_recipe_book_add(&bytes[..len]).err(),
            Some(CodecError::Truncated),
            "prefix {len}"
        );
    }

    // 越界分类 ID（RecipeBookCategories 仅 0..=12）
    let mut bad_category = encode_recipe_book_add(&RecipeBookAdd {
        entries: vec![RecipeBookAddEntry {
            contents: RecipeDisplayEntry {
                id: 0,
                display: RecipeDisplay::Shapeless {
                    ingredients: vec![],
                    result: SlotDisplay::Empty,
                    station: SlotDisplay::Empty,
                },
                group: None,
                category: 13,
                crafting_requirements: None,
            },
            flags: 0,
        }],
        replace: true,
    });
    assert!(decode_recipe_book_add(&bad_category).is_err());
    let cat_index = bad_category.len() - 4;
    bad_category[cat_index] = CATEGORY_CRAFTING_MISC as u8;
    assert!(decode_recipe_book_add(&bad_category).is_ok());

    // 非法显示类型 ID（5 越界）
    let mut bad_display = bytes.clone();
    bad_display[2] = 5;
    assert!(decode_recipe_book_add(&bad_display).is_err());

    // 非法 flags（仅 bit0/bit1 合法）
    let mut bad_flags = bytes.clone();
    bad_flags[bytes.len() - 2] = 0x04;
    assert_eq!(
        decode_recipe_book_add(&bad_flags),
        Err(CodecError::OutOfRange("entry_flags", 4))
    );

    // 非空的 DataComponentPatch（本插件严格拒绝）
    let item_stack = SlotDisplay::ItemStack { item: 3, count: 1 };
    assert_eq!(
        read_single_slot_display(&[5, 3, 1, 1, 0]),
        Err(CodecError::Unsupported("non-empty DataComponentPatch"))
    );
    assert_eq!(read_single_slot_display(&[5, 3, 1, 0, 0]), Ok(item_stack));
    assert_eq!(
        read_single_slot_display(&[7]),
        Err(CodecError::OutOfRange("slot_display_id", 7))
    );
    assert_eq!(
        read_single_slot_display(&[4, 0x80, 0x80, 0x80, 0x80, 0x80, 0x00]),
        Err(CodecError::InvalidVarInt)
    );
}

fn read_single_slot_display(bytes: &[u8]) -> Result<SlotDisplay, CodecError> {
    let mut encoded: Vec<u8> = vec![1, 0, RECIPE_DISPLAY_SHAPELESS as u8, 0];
    encoded.extend_from_slice(bytes); // result SlotDisplay
    encoded.extend_from_slice(&[0, 0, CATEGORY_CRAFTING_MISC as u8, 0, 0, 1]); // station, group, category, requirements, flags, replace
    decode_recipe_book_add(&encoded).map(|p| match &p.entries[0].contents.display {
        RecipeDisplay::Shapeless { result, .. } => result.clone(),
        _ => unreachable!(),
    })
}

#[test]
fn recipe_book_settings_roundtrip_and_strictness() {
    // 与 qexed_play_world::crafting::recipe_book_settings_payload 默认帧逐字节一致
    let default_bytes = vec![0; 8];
    assert_eq!(
        decode_recipe_book_settings(&default_bytes),
        Ok(RecipeBookSettings::default())
    );
    assert_eq!(
        encode_recipe_book_settings(&RecipeBookSettings::default()),
        default_bytes
    );

    let custom = RecipeBookSettings {
        crafting: TypeSettings {
            open: true,
            filtering: false,
        },
        furnace: TypeSettings {
            open: false,
            filtering: true,
        },
        blast_furnace: TypeSettings {
            open: true,
            filtering: true,
        },
        smoker: TypeSettings {
            open: true,
            filtering: false,
        },
    };
    let bytes = encode_recipe_book_settings(&custom);
    assert_eq!(bytes.len(), 8);
    assert_eq!(decode_recipe_book_settings(&bytes), Ok(custom));

    assert_eq!(decode_recipe_book_settings(&[]), Err(CodecError::Truncated));
    assert_eq!(
        decode_recipe_book_settings(&[0; 7]),
        Err(CodecError::Truncated)
    );
    assert_eq!(
        decode_recipe_book_settings(&[0; 9]),
        Err(CodecError::TrailingBytes(1))
    );
    assert_eq!(
        decode_recipe_book_settings(&[2, 0, 0, 0, 0, 0, 0, 0]),
        Err(CodecError::OutOfRange("bool", 2))
    );
}

#[test]
fn place_recipe_roundtrip_and_strictness() {
    let packet = PlaceRecipePacket {
        container_id: 21,
        recipe_index: 42,
        use_max_items: true,
    };
    let bytes = encode_place_recipe(&packet);
    assert_eq!(bytes, vec![21, 42, 1]);
    assert_eq!(decode_place_recipe(&bytes), Ok(packet));

    assert_eq!(decode_place_recipe(&[]), Err(CodecError::Truncated));
    assert_eq!(decode_place_recipe(&[21, 42]), Err(CodecError::Truncated));
    assert_eq!(
        decode_place_recipe(&[21, 42, 1, 0]),
        Err(CodecError::TrailingBytes(1))
    );
    assert_eq!(
        decode_place_recipe(&[21, 42, 2]),
        Err(CodecError::OutOfRange("bool", 2))
    );
    assert_eq!(
        decode_place_recipe(&[21, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F, 0]),
        Err(CodecError::OutOfRange("recipe_display_index", -1))
    );
    assert_eq!(
        decode_place_recipe(&[0x80, 0x80, 0x80, 0x80, 0x80, 0, 0]),
        Err(CodecError::InvalidVarInt)
    );
    assert_eq!(
        decode_recipe_book_remove(&encode_recipe_book_remove(&[1, 2, 3])),
        Ok(vec![1, 2, 3])
    );
    assert_eq!(
        decode_recipe_book_remove(&[1, 0xFF, 0xFF, 0xFF, 0xFF, 0x0F]),
        Err(CodecError::OutOfRange("recipe_display_id_index", -1))
    );
}
