//! 附魔/酿造/配置菜单点击与菜单执行（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    /// 附魔台选项按钮包（`minecraft:container_button_click`）。
    pub(super) fn handle_container_button_click_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(window_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        let Some(button) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if window_id == ENCHANTING_WINDOW_ID {
            return self.handle_enchanting_button_for(uuid, button);
        }
        Vec::new()
    }

    /// 附魔台窗口点击（0 物品、1 青金石、2..37 玩家背包）。
    pub(super) fn handle_enchanting_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let provider = enchanting::active_provider();
        let mut players = self.players.lock_shard(uuid);
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut sessions = self
            .enchanting_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(uuid) else {
            return Vec::new();
        };
        let inv_index = match slot {
            2..=28 => Some((slot - 2) as usize + 9),
            29..=37 => Some((slot - 29) as usize),
            _ => None,
        };
        if input == 1 {
            if slot == 0 || slot == 1 {
                let target = if slot == 0 {
                    &mut session.item
                } else {
                    &mut session.lapis
                };
                let stack = std::mem::replace(target, ItemStack::empty());
                *target = quick_move_into(&mut player.inventory.slots, stack);
                session.on_input_changed_with(provider.as_ref());
            } else if let Some(index) = inv_index {
                let stack = std::mem::replace(
                    &mut player.inventory.slots[index],
                    ItemStack::empty(),
                );
                let leftover = if session.item.is_empty() {
                    quick_move_into(std::slice::from_mut(&mut session.item), stack)
                } else if session.lapis.is_empty()
                    && self
                        .registry
                        .item(stack.item)
                        .is_some_and(|info| info.name == "minecraft:lapis_lazuli")
                {
                    quick_move_into(std::slice::from_mut(&mut session.lapis), stack)
                } else {
                    stack
                };
                player.inventory.slots[index] = leftover;
                session.on_input_changed_with(provider.as_ref());
            }
        } else {
        match slot {
            0 => {
                apply_furnace_slot_click(
                    &mut session.item,
                    &mut player.inventory.cursor,
                    button == 1,
                );
                session.on_input_changed_with(provider.as_ref());
            }
            1 => {
                let cursor = &player.inventory.cursor;
                if cursor.is_empty() || EnchantingSession::is_lapis(cursor) {
                    apply_furnace_slot_click(
                        &mut session.lapis,
                        &mut player.inventory.cursor,
                        button == 1,
                    );
                    session.on_input_changed_with(provider.as_ref());
                }
            }
            _ => {
                if let Some(index) = inv_index {
                    let creative = player.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = player.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = enchanting::enchanting_content_frame(session, &player.inventory);
        let data_frames = enchanting::enchanting_data_frames_with(session, provider.as_ref());
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(sessions);
        drop(players);
        let mut out = vec![content_frame];
        out.extend(data_frames);
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out
    }

    /// 附魔台按钮 0..=2：校验青金石与等级、随机附魔并扣费刷新。
    pub(super) fn handle_enchanting_button_for(&self, uuid: &Uuid, button: i32) -> ReplyFrames {
        let provider = enchanting::active_provider();
        let Ok(index) = usize::try_from(button) else {
            return Vec::new();
        };
        if index >= enchanting::OPTION_COUNT {
            return Vec::new();
        }
        let mut players = self.players.lock_shard(uuid);
        let Some(player) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let mut sessions = self
            .enchanting_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let Some(session) = sessions.get_mut(uuid) else {
            return Vec::new();
        };
        // 同一件物品在本次会话中已附魔过：拒绝重复点击选项。
        if session.used {
            return Vec::new();
        }
        let Some(option) = provider.option_for_slot(session, index) else {
            return Vec::new();
        };
        let survival = player.game_mode.is_survival_like();
        if survival
            && (player.xp_level < option.cost_levels || session.lapis.count < option.lapis_cost)
        {
            return Vec::new();
        }
        let Some(new_stack) = session.roll_option_with(provider.as_ref(), index) else {
            return Vec::new();
        };
        session.item = new_stack;
        let mut xp_frames = ReplyFrames::new();
        if survival {
            session.lapis.count -= option.lapis_cost;
            if session.lapis.count <= 0 {
                session.lapis = ItemStack::empty();
            }
            let new_level = (player.xp_level - option.cost_levels).max(0);
            let total = xp_total_for_level_progress(new_level, player.xp_progress);
            let (progress, level, total) = xp_state_for_total(total);
            player.xp_progress = progress;
            player.xp_level = level;
            player.xp_total = total;
            player.last_xp_sent = (progress, level, total);
            xp_frames.push((
                PACKET_SET_EXPERIENCE,
                set_experience_payload(progress, level, total),
            ));
        }
        session.consume_option();
        let content_frame = enchanting::enchanting_content_frame(session, &player.inventory);
        let data_frames = enchanting::enchanting_data_frames_with(session, provider.as_ref());
        let cursor_frame = set_cursor_item_payload(&player.inventory.cursor);
        drop(sessions);
        drop(players);
        let mut out = vec![content_frame];
        out.extend(data_frames);
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out.extend(xp_frames);
        out
    }

    /// 酿造台窗口点击（0..2 药水瓶、3 原料、4 燃料、5..40 玩家背包）。
    pub(super) fn handle_brewing_click_for(
        &self,
        uuid: &Uuid,
        slot: i16,
        button: u8,
        input: i32,
    ) -> ReplyFrames {
        let active = self
            .active_brewing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(uuid)
            .cloned();
        let Some((dimension, x, y, z)) = active else {
            return Vec::new();
        };
        let Some(entity) = self.block_entity(&dimension, x, y, z) else {
            return Vec::new();
        };
        let mut state = entity.brewing_state(self.registry);
        let mut players = self.players.lock_shard(uuid);
        let Some(session) = players.get_mut(uuid) else {
            return Vec::new();
        };
        let right = button == 1;
        let cursor = &mut session.inventory.cursor;
        if input == 1 {
            // Shift 点击：酿造台 ↔ 玩家背包。
            match slot {
                0..=2 => {
                    let index = slot as usize;
                    let stack =
                        std::mem::replace(&mut state.bottles[index], ItemStack::empty());
                    state.bottles[index] =
                        quick_move_into(&mut session.inventory.slots, stack);
                }
                3 | 4 => {
                    let target = if slot == 3 {
                        &mut state.ingredient
                    } else {
                        &mut state.fuel
                    };
                    let stack = std::mem::replace(target, ItemStack::empty());
                    *target = quick_move_into(&mut session.inventory.slots, stack);
                }
                _ => {
                    let inv_index = match slot {
                        5..=31 => Some((slot - 5) as usize + 9),
                        32..=40 => Some((slot - 32) as usize),
                        _ => None,
                    };
                    if let Some(index) = inv_index {
                        let stack = std::mem::replace(
                            &mut session.inventory.slots[index],
                            ItemStack::empty(),
                        );
                        let item_name = self
                            .registry
                            .item(stack.item)
                            .map(|info| info.name)
                            .unwrap_or("");
                        let mut leftover = stack;
                        if super::status_effects::is_brewing_potion_input_26_4_1(item_name) {
                            if let Some(bottle) = state.bottles.iter_mut().find(|bottle| {
                                bottle.is_empty()
                                    || (bottle.item == leftover.item
                                        && bottle.potion == leftover.potion
                                        && bottle.count < crate::player::MAX_STACK)
                            }) {
                                leftover = quick_move_into(std::slice::from_mut(bottle), leftover);
                            }
                        } else if super::status_effects::is_brewing_fuel_26_4_1(item_name)
                            && (state.fuel.is_empty()
                                || (state.fuel.item == leftover.item
                                    && state.fuel.count < crate::player::MAX_STACK))
                        {
                            leftover = quick_move_into(
                                std::slice::from_mut(&mut state.fuel),
                                leftover,
                            );
                        } else if super::status_effects::is_brewing_reagent_26_4_1(item_name)
                            && (state.ingredient.is_empty()
                                || (state.ingredient.item == leftover.item
                                    && state.ingredient.count < crate::player::MAX_STACK))
                        {
                            leftover = quick_move_into(
                                std::slice::from_mut(&mut state.ingredient),
                                leftover,
                            );
                        }
                        session.inventory.slots[index] = leftover;
                    }
                }
            }
        } else {
        match slot {
            0..=2 => {
                let index = slot as usize;
                let cursor_ok = cursor.is_empty()
                    || self
                        .registry
                        .item(cursor.item)
                        .is_some_and(|info| super::status_effects::is_brewing_potion_input_26_4_1(info.name));
                if cursor_ok {
                    apply_furnace_slot_click(&mut state.bottles[index], cursor, right);
                }
            }
            3 => {
                let ingredient_ok = cursor.is_empty()
                    || self
                        .registry
                        .item(cursor.item)
                        .is_some_and(|info| super::status_effects::is_brewing_reagent_26_4_1(info.name));
                if ingredient_ok {
                    apply_furnace_slot_click(&mut state.ingredient, cursor, right);
                }
            }
            4 => {
                let fuel_ok = cursor.is_empty()
                    || self
                        .registry
                        .item(cursor.item)
                        .is_some_and(|info| super::status_effects::is_brewing_fuel_26_4_1(info.name));
                if fuel_ok {
                    apply_furnace_slot_click(&mut state.fuel, cursor, right);
                }
            }
            _ => {
                let inv_index = match slot {
                    5..=31 => Some((slot - 5) as usize + 9),
                    32..=40 => Some((slot - 32) as usize),
                    _ => None,
                };
                if let Some(index) = inv_index {
                    let creative = session.game_mode.is_creative();
                    let menu_slot = inventory_to_menu_slot(index);
                    let _ = session.inventory.click(menu_slot, (button as i8) & 1, 0, creative);
                }
            }
        }
        }
        let content_frame = brewing::brewing_content_frame(&state, &session.inventory);
        let data_frames = brewing::brewing_data_frames(&state);
        let cursor_frame = set_cursor_item_payload(&session.inventory.cursor);
        drop(players);
        let mut entity = entity;
        entity.set_brewing_state(&state, self.registry);
        let mut out = self.set_block_entity(&dimension, entity);
        out.push(content_frame);
        out.extend(data_frames);
        out.push((PACKET_SET_CURSOR_ITEM, cursor_frame));
        out
    }

    /// 配置箱子菜单点击：清光标、重同步内容、执行槽位动作。
    pub(super) fn handle_menu_click_for(&self, uuid: &Uuid, slot: i16, button: u8) -> ReplyFrames {
        let active = self
            .active_menu
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(uuid);
        let mut out = vec![(
            PACKET_CONTAINER_SET_SLOT,
            container_set_slot_payload_for(-1, 0, -1, &MenuItemStack::empty()),
        )];
        let action = if self.menus.enabled() {
            active
                .as_deref()
                .and_then(|id| self.menus.resolve_menu(id))
                .map(|menu| {
                    out.push((
                        PACKET_CONTAINER_SET_CONTENT,
                        self.menus.content_payload(self.registry, menu),
                    ));
                    menu.items
                        .iter()
                        .find(|item| i32::from(item.slot) == i32::from(slot))
                        .map(|item| item.action.clone())
                        .unwrap_or_default()
                })
                .unwrap_or_default()
        } else {
            MenuAction::default()
        };
        let _ = button;
        if self.run_menu_action(uuid, action, &mut out).is_none() {
            out.push((
                PACKET_CONTAINER_CLOSE,
                container_close_payload(menu_window_id()),
            ));
        }
        out
    }

    /// `ServerboundContainerClosePacket`：window_id VarInt。
    pub(super) fn handle_container_close_for(&self, uuid: &Uuid, payload: &[u8]) -> ReplyFrames {
        let mut idx = 0;
        let Some(window_id) = read_varint(payload, &mut idx) else {
            return Vec::new();
        };
        if window_id == menu_window_id() {
            self.active_menu
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == CONTAINER_WINDOW_ID {
            self.active_container
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == FURNACE_WINDOW_ID {
            self.active_furnace
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == ANVIL_WINDOW_ID {
            let session = self
                .anvils
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
            if let Some(session) = session {
                let mut players = self.players.lock_shard(uuid);
                if let Some(player) = players.get_mut(uuid) {
                    for stack in [session.left, session.right] {
                        if !stack.is_empty() {
                            let _ = player.inventory.add_stack(stack);
                        }
                    }
                }
            }
        }
        if window_id == ENCHANTING_WINDOW_ID {
            let session = self
                .enchanting_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
            if let Some(session) = session {
                let mut players = self.players.lock_shard(uuid);
                if let Some(player) = players.get_mut(uuid) {
                    for stack in [session.item, session.lapis] {
                        if !stack.is_empty() {
                            let _ = player.inventory.add_stack(stack);
                        }
                    }
                }
            }
        }
        if window_id == SMITHING_WINDOW_ID {
            let session = self
                .smithing_sessions
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
            if let Some(session) = session {
                let mut players = self.players.lock_shard(uuid);
                if let Some(player) = players.get_mut(uuid) {
                    for stack in [session.template, session.base, session.addition] {
                        if !stack.is_empty() {
                            let _ = player.inventory.add_stack(stack);
                        }
                    }
                }
            }
        }
        if window_id == GRINDSTONE_WINDOW_ID {
            let session = self
                .grindstones
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
            if let Some(session) = session {
                let mut players = self.players.lock_shard(uuid);
                if let Some(player) = players.get_mut(uuid) {
                    for stack in [session.left, session.right] {
                        if !stack.is_empty() {
                            let _ = player.inventory.add_stack(stack);
                        }
                    }
                }
            }
        }
        if window_id == BREWING_WINDOW_ID {
            self.active_brewing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == ENDER_CHEST_WINDOW_ID {
            self.active_ender_chest
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if window_id == BEACON_WINDOW_ID {
            self.active_beacon
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(uuid);
        }
        if external_bridge::has_sink()
            && let Some(player) = self.external_player(uuid) {
                let _ = external_bridge::dispatch(ExternalEvent::ContainerClose {
                    player,
                    window_id,
                });
            }
        Vec::new()
    }

    /// 执行菜单配置动作；返回新打开的菜单 id（无则返回 `None`，由调用方关闭窗口）。
    pub(super) fn run_menu_action(
        &self,
        uuid: &Uuid,
        action: MenuAction,
        out: &mut ReplyFrames,
    ) -> Option<String> {
        match action.kind {
            MenuActionKind::None => None,
            MenuActionKind::OpenMenu => self.open_menu_for(uuid, &action.target, out),
            MenuActionKind::Transfer => {
                let message = action.message.trim();
                if !message.is_empty() {
                    Self::system_msg(out, message);
                }
                let target = action.target.trim();
                if let Some((host, port)) = target.rsplit_once(':')
                    && !host.is_empty()
                        && let Ok(port) = port.parse::<u16>() {
                            out.push((PACKET_TRANSFER, transfer_payload(host, port)));
                            return None;
                        }
                if commands::validate_server_name(target).is_ok() {
                    out.push((
                        PACKET_CUSTOM_PAYLOAD,
                        custom_payload_payload(
                            BUNGEECORD_CHANNEL_MODERN,
                            &bungeecord_connect_payload(target),
                        ),
                    ));
                }
                None
            }
            MenuActionKind::Command => {
                let line = action
                    .target
                    .trim()
                    .trim_start_matches('/')
                    .trim()
                    .to_string();
                if !line.is_empty() {
                    out.extend(self.execute_command_for(uuid, &line));
                }
                self.active_menu
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(uuid)
                    .cloned()
            }
            MenuActionKind::Message => {
                let text = if action.message.trim().is_empty() {
                    action.target.trim()
                } else {
                    action.message.trim()
                };
                if !text.is_empty() {
                    Self::system_msg(out, text);
                }
                None
            }
            MenuActionKind::HidePlayers => {
                out.extend(self.set_players_visible(uuid, false));
                None
            }
            MenuActionKind::ShowPlayers => {
                out.extend(self.set_players_visible(uuid, true));
                None
            }
            MenuActionKind::TogglePlayers => {
                let hidden = self
                    .hidden_players
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .contains(uuid);
                out.extend(self.set_players_visible(uuid, hidden));
                None
            }
        }
    }

    /// 打开配置菜单；未启用或未命中时返回 `None` 且不发任何帧。
    pub(super) fn open_menu_for(&self, uuid: &Uuid, menu_id: &str, out: &mut ReplyFrames) -> Option<String> {
        if !self.menus.enabled() {
            return None;
        }
        let menu = self.menus.resolve_menu(menu_id)?;
        out.extend(self.menus.open_frames(self.registry, menu));
        self.active_menu
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(*uuid, menu.id.clone());
        Some(menu.id.clone())
    }

}
