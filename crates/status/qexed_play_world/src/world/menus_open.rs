//! 末影箱/锻造/砂轮/铁砧/附魔/酿造/容器窗口与广播（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    /// 打开末影箱窗口（窗口 29 / `generic_9x3`，读取玩家个人末影箱 27 格）。
    pub fn open_ender_chest_for(&self, uuid: &Uuid) -> ReplyFrames {
        let players = self.players.lock_shard(uuid);
        let Some(session) = players.get(uuid) else {
            return Vec::new();
        };
        self.active_ender_chest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid);
        let mut out = containers::ender_chest_open_frames();
        out.push((
            PACKET_CONTAINER_SET_CONTENT,
            containers::ender_chest_content_payload(&session.ender_chest, &session.inventory),
        ));
        out
    }

    /// 末影箱窗口点击（0..26 末影箱、27..62 玩家背包）。
    pub(super) fn handle_ender_chest_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        if !self
            .active_ender_chest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains(uuid)
        {
            return Vec::new();
        }
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let size = containers::ENDER_CHEST_SLOTS;
        if input == 1 {
            if slot >= 0 && (slot as usize) < size {
                let stack = std::mem::replace(
                    &mut session.ender_chest[slot as usize],
                    ItemStack::empty(),
                );
                session.ender_chest[slot as usize] =
                    quick_move_into(&mut session.inventory.slots, stack);
            } else if let Some(index) = containers::container_slot_to_inventory(slot, size) {
                let stack = std::mem::replace(
                    &mut session.inventory.slots[index],
                    ItemStack::empty(),
                );
                session.inventory.slots[index] =
                    quick_move_into(&mut session.ender_chest, stack);
            } else {
                return Vec::new();
            }
        } else if slot >= 0 && (slot as usize) < size {
            apply_furnace_slot_click(
                &mut session.ender_chest[slot as usize],
                &mut session.inventory.cursor,
                button == 1,
            );
        } else if let Some(index) = containers::container_slot_to_inventory(slot, size) {
            let creative = session.game_mode.is_creative();
            let menu_slot = inventory_to_menu_slot(index);
            let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
        } else {
            return Vec::new();
        }
        let content = containers::ender_chest_content_payload(&session.ender_chest, &session.inventory);
        let cursor = set_cursor_item_payload(&session.inventory.cursor);
        vec![
            (PACKET_CONTAINER_SET_CONTENT, content),
            (PACKET_SET_CURSOR_ITEM, cursor),
        ]
    }

    /// 打开锻造台窗口（窗口 28 / 菜单类型 22）。
    pub fn open_smithing_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let session = SmithingSession {
            dimension,
            x,
            y,
            z,
            ..SmithingSession::default()
        };
        self.smithing_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, session.clone());
        let mut out = smithing::smithing_open_frames();
        let players = self.players.lock_shard(uuid);
        if let Some(player) = players.get(uuid) {
            out.push(smithing::smithing_content_frame(
                &session,
                &player.inventory,
            ));
        }
        out
    }

    /// 打开砂轮窗口（窗口 27 / 菜单类型 16）。
    pub fn open_grindstone_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let session = GrindstoneSession {
            dimension,
            x,
            y,
            z,
            ..GrindstoneSession::default()
        };
        self.grindstones
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, session.clone());
        let mut out = grindstone::grindstone_open_frames();
        let players = self.players.lock_shard(uuid);
        if let Some(player) = players.get(uuid) {
            out.push(grindstone::grindstone_content_frame(
                &session,
                &player.inventory,
            ));
        }
        out
    }

    /// 打开铁砧窗口并建立玩家级会话（左右输入与重命名文本）。
    pub fn open_anvil_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let session = AnvilSession {
            dimension,
            x,
            y,
            z,
            ..AnvilSession::default()
        };
        self.anvils
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, session.clone());
        let mut out = anvil::anvil_open_frames();
        let players = self.players.lock_shard(uuid);
        if let Some(player) = players.get(uuid) {
            out.push(anvil::anvil_content_frame(&session, &player.inventory));
        }
        out.push(anvil::anvil_cost_frame(&session));
        out
    }

    /// 打开附魔台窗口：创建会话（物品/青金石槽与三档选项）并下发内容与数据属性。
    pub fn open_enchanting_table_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let seed = (self.seed as u64
            ^ (x as i64 as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (y as i64 as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9)
            ^ (z as i64 as u64).wrapping_mul(0x94D0_49BB_1331_11EB)
            ^ (uuid.as_u128() as u64)) as i64;
        let provider = enchanting::active_provider();
        let mut session = EnchantingSession::new(dimension.clone(), x, y, z, seed);
        session.bookshelves = enchanting::count_bookshelves(
            &dimension,
            x,
            y,
            z,
            self.registry,
            |dim, bx, by, bz| self.get_block_cached(dim, bx, by, bz),
        );
        session.recompute_with(provider.as_ref());
        self.enchanting_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, session.clone());
        let mut out = enchanting::enchanting_open_frames();
        let players = self.players.lock_shard(uuid);
        if let Some(player) = players.get(uuid) {
            out.push(enchanting::enchanting_content_frame(
                &session,
                &player.inventory,
            ));
            out.extend(enchanting::enchanting_data_frames_with(
                &session,
                provider.as_ref(),
            ));
        }
        out
    }

    /// 打开酿造台窗口并绑定方块实体坐标。
    pub fn open_brewing_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        self.active_brewing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, (dimension.clone(), x, y, z));
        let mut out = brewing::brewing_open_frames();
        if let Some(entity) = self.block_entity(&dimension, x, y, z) {
            let state = entity.brewing_state(self.registry);
            let players = self.players.lock_shard(uuid);
            if let Some(player) = players.get(uuid) {
                out.push(brewing::brewing_content_frame(&state, &player.inventory));
            }
            out.extend(brewing::brewing_data_frames(&state));
        }
        out
    }

    /// 打开方块容器（箱子/木桶/潜影盒）窗口并绑定方块实体坐标。
    pub fn open_container_for(
        &self,
        uuid: &Uuid,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) -> ReplyFrames {
        let Some(dimension) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        let Some(entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        if !containers::is_container_block_entity(&entity) {
            return Vec::new();
        }
        let size = entity.container_size();
        if size == 0 || size % 9 != 0 {
            return Vec::new();
        }
        let items = entity.items(self.registry);
        self.active_container
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, (dimension.clone(), x, y, z));
        let mut out =
            containers::container_open_frames(containers::container_title(&entity), size);
        let inventory = self
            .players.lock_shard(uuid)
            .get(uuid)
            .map(|session| session.inventory.clone());
        if let Some(inventory) = inventory {
            out.push((
                PACKET_CONTAINER_SET_CONTENT,
                containers::container_content_payload(&items, &inventory),
            ));
        }
        out
    }

}
