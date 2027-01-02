//! 区块分片缓存、加载/淘汰/持久化与方块读写（`PlayWorld` 分片实现，零行为变更）。

use super::*;
use qexed_block_behavior::{Direction as BehaviorDirection, NeighborChangedEvent};

/// 6 邻域偏移 → 行为分发方向（`from` 表示变更邻块相对被通知方块的方向）。
#[inline]
fn behavior_neighbor_direction(dx: i32, dy: i32, dz: i32) -> BehaviorDirection {
    match (dx, dy, dz) {
        (0, 0, -1) => BehaviorDirection::North,
        (0, 0, 1) => BehaviorDirection::South,
        (-1, 0, 0) => BehaviorDirection::West,
        (1, 0, 0) => BehaviorDirection::East,
        (0, 1, 0) => BehaviorDirection::Up,
        _ => BehaviorDirection::Down,
    }
}

/// 26.4.1 `Block.isExceptionForConnection`：树叶、屏障、南瓜、雕刻南瓜、南瓜灯、西瓜、潜影盒。
fn is_connection_exception(base: &str) -> bool {
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    short.ends_with("_leaves")
        || short.ends_with("_shulker_box")
        || matches!(
            short,
            "barrier"
                | "carved_pumpkin"
                | "jack_o_lantern"
                | "melon"
                | "pumpkin"
                | "shulker_box"
        )
}

/// 26.4.1 `BlockTags.WALL_POST_OVERRIDE`（官方 jar tags）+ Wiki 红石线覆盖：
/// 火把、绊线、告示牌、旗帜、压力板、仙人掌花、蘑菇、红石线。
fn is_wall_post_override(base: &str) -> bool {
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    matches!(
        short,
        "torch"
            | "soul_torch"
            | "redstone_torch"
            | "copper_torch"
            | "tripwire"
            | "tripwire_hook"
            | "cactus_flower"
            | "brown_mushroom"
            | "red_mushroom"
            | "redstone_wire"
    ) || short.ends_with("_sign")
        || short.ends_with("_hanging_sign")
        || short.ends_with("_banner")
        || short.ends_with("_pressure_plate")
}

fn is_wall(base: &str) -> bool {
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    short == "wall" || short.ends_with("_wall")
}

fn is_fence(base: &str) -> bool {
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    short == "fence" || short.ends_with("_fence")
}

/// 26.4.1 `BlockTags.WOODEN_FENCES`：除下界砖栅栏外的所有栅栏。
fn is_wooden_fence(base: &str) -> bool {
    is_fence(base) && base != "minecraft:nether_brick_fence"
}

fn is_fence_gate(base: &str) -> bool {
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    short.ends_with("_fence_gate")
}

/// 26.4.1 `IronBarsBlock` 子类：铁栏杆、铜栏杆、玻璃板与所有染色玻璃板。
fn is_bar_or_pane(base: &str) -> bool {
    let short = base.strip_prefix("minecraft:").unwrap_or(base);
    short == "iron_bars"
        || short == "glass_pane"
        || short.ends_with("_bars")
        || short.ends_with("_glass_pane")
}

fn opposite_dir(dir: &str) -> &'static str {
    match dir {
        "north" => "south",
        "south" => "north",
        "east" => "west",
        _ => "east",
    }
}

fn dir_axis(dir: &str) -> &'static str {
    match dir {
        "north" | "south" => "z",
        _ => "x",
    }
}

/// 26.4.1 `FenceGateBlock.connectsToDirection(state, direction)`：
/// `gate.facing.getAxis() == direction.getClockWise().getAxis()`。
fn fence_gate_connects(gate_props: &std::collections::HashMap<&str, &str>, dir_to_gate: &str) -> bool {
    let Some(facing) = gate_props.get("facing").copied() else {
        return false;
    };
    let dir_from_gate = opposite_dir(dir_to_gate);
    let clockwise = tools::horizontal_clockwise(dir_from_gate);
    dir_axis(facing) == dir_axis(clockwise)
}

/// 26.4.1 `WallBlock.connectsTo`：相邻墙、完整固体、铁栏杆/玻璃板、连通的栅栏门；
/// **不包含栅栏、花、火把、铁轨、地毯等非完整方块**。
fn wall_connects_to(
    nb_base: &str,
    nb_props: &std::collections::HashMap<&str, &str>,
    dir_to_nb: &str,
) -> bool {
    is_wall(nb_base)
        || tools::is_full_cube_block(nb_base)
        || is_connection_exception(nb_base)
        || is_bar_or_pane(nb_base)
        || (is_fence_gate(nb_base) && fence_gate_connects(nb_props, dir_to_nb))
}

/// 26.4.1 `FenceBlock.connectsTo`：完整固体、同类木栅栏/同类下界砖栅栏、连通的栅栏门；
/// 木栅栏与下界砖栅栏互不连接。
fn fence_connects_to(
    this_base: &str,
    nb_base: &str,
    nb_props: &std::collections::HashMap<&str, &str>,
    dir_to_nb: &str,
) -> bool {
    tools::is_full_cube_block(nb_base)
        || is_connection_exception(nb_base)
        || (is_fence(nb_base) && is_wooden_fence(this_base) == is_wooden_fence(nb_base))
        || (is_fence_gate(nb_base) && fence_gate_connects(nb_props, dir_to_nb))
}

/// 26.4.1 `IronBarsBlock.attachsTo`：同类玻璃板/染色玻璃板/铁栏杆、完整固体、墙。
fn pane_connects_to(nb_base: &str) -> bool {
    is_bar_or_pane(nb_base)
        || tools::is_full_cube_block(nb_base)
        || is_connection_exception(nb_base)
        || is_wall(nb_base)
}

/// 红石功率/连接/受电状态切换：不改变碰撞形状、光照或方块实体。
fn redstone_only_state_change(prev: &str, next: &str) -> bool {
    let (pb, pp) = redstone::parse_state_name(prev);
    let (nb, np) = redstone::parse_state_name(next);
    if pb != nb {
        return false;
    }
    if pb == "minecraft:redstone_wire" {
        return true;
    }
    let redstone_family = matches!(
        pb,
        "minecraft:repeater"
            | "minecraft:comparator"
            | "minecraft:redstone_torch"
            | "minecraft:redstone_wall_torch"
            | "minecraft:lever"
            | "minecraft:stone_button"
            | "minecraft:oak_button"
    );
    redstone_family
        && pp.iter().all(|(key, value)| {
            matches!(*key, "powered" | "locked" | "lit" | "power")
                || np.get(key) == Some(value)
        })
}

impl PlayWorld {
    pub fn center(&self) -> (i32, i32) {
        self.center_for(&Uuid::nil())
    }

    pub fn center_for(&self, uuid: &Uuid) -> (i32, i32) {
        self.players.lock_shard(uuid)
            .get(uuid)
            .map(|session| session.center)
            .unwrap_or((0, 0))
    }

    pub fn sent_chunks(&self) -> HashSet<(i32, i32)> {
        self.sent_chunks_for(&Uuid::nil())
    }

    pub fn sent_chunks_for(&self, uuid: &Uuid) -> HashSet<(i32, i32)> {
        self.players.lock_shard(uuid)
            .get(uuid)
            .map(|session| session.sent.clone())
            .unwrap_or_default()
    }

    /// 玩家会话快照（只读副本；未进入世界返回 `None`）。
    pub fn session_snapshot(&self, uuid: &Uuid) -> Option<PlayerSession> {
        self.players.lock_shard(uuid)
            .get(uuid)
            .cloned()
    }

    pub fn pending_count(&self) -> usize {
        let queue = self.work.inner.lock().unwrap_or_else(|e| e.into_inner());
        queue.queued.len() + queue.inflight.len()
    }

    pub fn ready_len(&self) -> usize {
        self.ready
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .map(Vec::len)
            .sum()
    }

    /// 流体调度队列剩余位置数（用于测试判定流体何时稳定）。
    pub fn fluid_pending_count(&self) -> usize {
        self.fluid_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
    }

    /// 测试/工具用：当前在线玩家 UUID 快照（`micro_world::tick` 逐玩家拉取就绪区块帧）。
    pub fn online_uuids_for_tests(&self) -> Vec<Uuid> {
        self.players.fold_shards(Vec::new(), |mut out, players| {
            out.extend(players.keys().copied());
            out
        })
    }

    /// 读取或惰性生成主世界区块：启用存档时优先读 `.mca`，否则经 `CoreSdk::generate_chunk_in`。
    pub fn chunk(&self, cx: i32, cz: i32) -> Result<(), String> {
        self.chunk_in(OVERWORLD, cx, cz)
    }

    /// 区块所属缓存分片（不同区域互不争用同一把锁）。
    pub(super) fn chunk_shard(&self, dimension: &str, cx: i32, cz: i32) -> &Mutex<ChunkShard> {
        &self.chunks[region::chunk_shard_index(dimension, cx, cz, region::CHUNK_SHARDS)]
    }

    /// 锁外读取区块 `Arc`（无需持有整个维度/全局缓存锁）。
    pub(super) fn chunk_arc(&self, dimension: &str, cx: i32, cz: i32) -> Option<Arc<ChunkData>> {
        let guard = self
            .chunk_shard(dimension, cx, cz)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        guard.get(&(dimension.to_string(), cx, cz)).cloned()
    }

    fn note_block_entities(&self, dimension: &str, cx: i32, cz: i32, chunk: &ChunkData) {
        let key = (dimension.to_string(), cx, cz);
        let mut active = self
            .active_block_entity_chunks
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if chunk.block_entities.is_empty() {
            active.remove(&key);
        } else {
            active.insert(key);
        }
    }

    /// 仅返回含方块实体的已加载区块快照，避免 tick 热路径扫描全部缓存区块。
    pub(super) fn active_block_entity_entries(&self) -> Vec<(String, i32, i32, Arc<ChunkData>)> {
        let keys: Vec<(String, i32, i32)> = self
            .active_block_entity_chunks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .cloned()
            .collect();
        let mut out = Vec::with_capacity(keys.len());
        for (dimension, cx, cz) in keys {
            if let Some(chunk) = self.chunk_arc(&dimension, cx, cz) {
                out.push((dimension, cx, cz, chunk));
            }
        }
        out
    }

    pub(super) fn insert_chunk(&self, dimension: &str, cx: i32, cz: i32, data: ChunkData) {
        let mut guard = self
            .chunk_shard(dimension, cx, cz)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let entry = match guard.entry((dimension.to_string(), cx, cz)) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                CACHED_CHUNK_COUNT.fetch_add(1, Ordering::Relaxed);
                slot.insert(Arc::new(data))
            }
            std::collections::hash_map::Entry::Occupied(slot) => slot.into_mut(),
        };
        self.note_block_entities(dimension, cx, cz, entry);
    }

    /// 替换已有区块缓存（用于把历史 void/残缺区块修复为引擎重生成的完整地形）。
    /// 与 `insert_chunk` 的「已存在则保留」语义不同，这里必须真正覆盖旧 `Arc`。
    pub(super) fn replace_chunk(&self, dimension: &str, cx: i32, cz: i32, data: ChunkData) {
        let key = (dimension.to_string(), cx, cz);
        let mut guard = self
            .chunk_shard(dimension, cx, cz)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        match guard.entry(key) {
            std::collections::hash_map::Entry::Vacant(slot) => {
                CACHED_CHUNK_COUNT.fetch_add(1, Ordering::Relaxed);
                let entry = slot.insert(Arc::new(data));
                self.note_block_entities(dimension, cx, cz, entry);
            }
            std::collections::hash_map::Entry::Occupied(slot) => {
                let entry = slot.into_mut();
                *entry = Arc::new(data);
                self.note_block_entities(dimension, cx, cz, entry);
            }
        }
    }

    /// 在单分片锁内按写时复制修改区块，返回 `f` 的结果。
    pub(super) fn with_chunk_mut<R>(
        &self,
        dimension: &str,
        cx: i32,
        cz: i32,
        f: impl FnOnce(&mut ChunkData) -> Option<R>,
    ) -> Option<R> {
        let key = (dimension.to_string(), cx, cz);
        let mut guard = self
            .chunk_shard(dimension, cx, cz)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let chunk = guard.get_mut(&key)?;
        let result = f(Arc::make_mut(chunk));
        self.note_block_entities(dimension, cx, cz, chunk);
        result
    }

    /// 仅移除未标脏的区块（玩家移出视距后的缓存回收）。
    pub(super) fn remove_unsent_chunk(&self, dimension: &str, cx: i32, cz: i32) {
        let key = (dimension.to_string(), cx, cz);
        let mut guard = self
            .chunk_shard(dimension, cx, cz)
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        if guard.get(&key).is_some_and(|data| !data.dirty) {
            guard.remove(&key);
            CACHED_CHUNK_COUNT.fetch_sub(1, Ordering::Relaxed);
            let mut active = self
                .active_block_entity_chunks
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            active.remove(&key);
        }
    }

    /// 维度缓存超限时淘汰离中心最远、且未发送给玩家的干净区块。
    pub(super) fn prune_dimension_chunks(
        &self,
        dimension: &str,
        center: (i32, i32),
        sent: &HashSet<(i32, i32)>,
        max_chunks: usize,
    ) {
        // 每 20 tick 最多扫描一次全部分片：玩家移动热路径无需逐次遍历 64 把分片锁。
        let now = self.world_tick.load(Ordering::Relaxed);
        if now.saturating_sub(self.last_prune_tick.swap(now, Ordering::Relaxed)) < 20 {
            return;
        }
        // 缓存区块总数不超过上限时无需扫描 64 把区块分片锁。
        if CACHED_CHUNK_COUNT.load(Ordering::Relaxed) <= max_chunks {
            return;
        }
        let mut coords = Vec::new();
        for shard in &self.chunks {
            let guard = shard.lock().unwrap_or_else(|e| e.into_inner());
            for (dim, cx, cz) in guard.keys() {
                if dim == dimension {
                    coords.push((*cx, *cz));
                }
            }
        }
        if coords.len() <= max_chunks {
            return;
        }
        coords.sort_by_key(|&(x, z)| {
            std::cmp::Reverse((x - center.0).abs().max((z - center.1).abs()))
        });
        let excess = coords.len() - max_chunks;
        for (cx, cz) in coords.into_iter().take(excess) {
            if !sent.contains(&(cx, cz)) {
                // 原版：区块卸载前先落盘，再释放内存缓存；内存表示可与 .mca 结构不同。
                self.persist_chunk_now(dimension, cx, cz);
                self.remove_unsent_chunk(dimension, cx, cz);
            }
        }
    }

    /// 只收集缓存区块坐标（不克隆 Arc），用于随机刻等仅需坐标的采样。
    pub(super) fn all_chunk_coords(&self) -> Vec<(String, i32, i32)> {
        let mut out = Vec::new();
        for shard in &self.chunks {
            let guard = shard.lock().unwrap_or_else(|e| e.into_inner());
            out.extend(guard.keys().cloned());
        }
        out
    }

    /// 读取或惰性生成指定维度区块：启用存档时优先读该维度 `.mca`；
    /// 原版三维度经 `CoreSdk::generate_chunk_in` 交给当前区块引擎/自定义世界，
    /// 自定义维度直接使用纯空气 void 区块（插件自建场馆，不触发地形生成）。
    pub fn chunk_in(&self, dimension: &str, cx: i32, cz: i32) -> Result<(), String> {
        let dimension = dimension::normalize(dimension)
            .ok_or_else(|| format!("invalid dimension `{dimension}`"))?;
        let key = (dimension.clone(), (cx, cz));
        loop {
            if self.chunk_arc(&dimension, cx, cz).is_some() {
                return Ok(());
            }
            {
                let mut loading = self.loading.lock().unwrap_or_else(|e| e.into_inner());
                if loading.contains(&key) {
                    // 其他线程正在生成/读取同一区块：等待其完成后重新检查缓存。
                    let guard = self
                        .loading_cond
                        .wait(loading)
                        .unwrap_or_else(|e| e.into_inner());
                    drop(guard);
                    continue;
                }
                loading.insert(key.clone());
            }
            // 单飞令牌在 drop（含 panic）时释放并唤醒等待者。
            let _guard = LoadingGuard { world: self, key };
            return self.load_chunk_in(&dimension, cx, cz);
        }
    }

    /// 单飞保护内的实际加载路径：存档优先（经地形校验），其次调试 void / 自定义维度 / 区块引擎生成。
    pub(super) fn load_chunk_in(&self, dimension: &str, cx: i32, cz: i32) -> Result<(), String> {
        let dimension = dimension.to_string();
        let vanilla = dimension::is_vanilla(&dimension);
        let editor_mode = self.test_world_editor.load(Ordering::Relaxed);
        let base_isolated = self
            .save_dir
            .as_deref()
            .is_some_and(Self::is_debug_editor_save_root);
        let mut stale_disk_chunk = false;

        // 调试模式从正式存档根启动时禁止读取生产 `.mca`；只有独立 debug 根允许读盘。
        // 正式模式下，主世界三维度读盘后必须通过 `has_vanilla_terrain()` + 高度图校验，
        // 历史 void/残缺 .mca 直接丢弃并回退引擎重生成，随后标脏覆写该磁盘区块。
        let disk_save = self.effective_save_dir();
        if let Some(save) = disk_save.as_deref()
            && (!editor_mode || base_isolated)
            && let Ok(Some(bytes)) = self.read_disk_chunk(save, &dimension, cx, cz)
        {
            match ChunkData::from_nbt(&bytes, self.registry) {
                Ok(data) => {
                    let valid = !vanilla
                        || editor_mode
                        || (data.has_vanilla_terrain() && data.has_valid_client_heightmaps());
                    if valid {
                        self.insert_chunk(&dimension, cx, cz, data);
                        return Ok(());
                    }
                    // 残缺磁盘区块：先确认当前引擎能否重新生成完整原版地形；
                    // 能则替换并标脏覆写 .mca（不删除用户文件），不能则保留原磁盘数据
                    // （兼容无区块引擎的纯内存/单测空气区块夹具）。
                    if let Ok(nbt) = self.core.generate_chunk_in(&dimension, cx, cz)
                        && let Ok(mut regenerated) = ChunkData::from_nbt(&nbt, self.registry)
                        && regenerated.has_vanilla_terrain()
                        && regenerated.has_valid_client_heightmaps()
                    {
                        log::warn!(
                            "[qexed_play_world] regenerate empty/incomplete {dimension} chunk ({cx}, {cz}) from .mca"
                        );
                        regenerated.dirty = true;
                        self.insert_chunk(&dimension, cx, cz, regenerated);
                        return Ok(());
                    }
                    log::warn!(
                        "[qexed_play_world] no vanilla chunk engine for {dimension} ({cx}, {cz}); keeping .mca data"
                    );
                    self.insert_chunk(&dimension, cx, cz, data);
                    return Ok(());
                }
                Err(err) => {
                    log::warn!(
                        "[qexed_play_world] invalid {dimension} chunk ({cx}, {cz}) in .mca: {err}; regenerating"
                    );
                    stale_disk_chunk = true;
                }
            }
        }
        // 测试世界编辑器或未隔离的调试模式：空白场地不落生产存档，也不生成原版地形。
        if editor_mode {
            self.insert_chunk(&dimension, cx, cz, ChunkData::void(cx, cz, self.registry));
            return Ok(());
        }
        // 自定义维度为插件通过 `world_set_blocks` 自建的纯 void 场馆：不调用区块引擎，
        // 避免回退 Overworld 地形生成（地下深板岩洞/临时生成区块超时）。
        // 存档优先、按维度分隔的缓存与脏区块持久化路径保持原样。
        if !vanilla {
            self.insert_chunk(&dimension, cx, cz, ChunkData::void(cx, cz, self.registry));
            return Ok(());
        }
        // 注入的区块来源（测试/宿主扩展 API）：优先于默认引擎；
        // `Ok(None)` 表示该来源不处理，继续走默认链。
        if let Some(source) = self
            .chunk_source
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            match source(&dimension, cx, cz) {
                Ok(Some(bytes)) => {
                    let mut data = ChunkData::from_nbt(&bytes, self.registry)?;
                    if stale_disk_chunk {
                        data.dirty = true;
                    }
                    self.insert_chunk(&dimension, cx, cz, data);
                    return Ok(());
                }
                Ok(None) => {}
                Err(err) => return Err(err),
            }
        }
        let nbt = self.core.generate_chunk_in(&dimension, cx, cz)?;
        let mut data = ChunkData::from_nbt(&nbt, self.registry)?;
        if stale_disk_chunk {
            // 不删除用户存档文件：重生成的完整地形标脏，由持久化线程覆写该残缺 .mca。
            data.dirty = true;
        }
        self.insert_chunk(&dimension, cx, cz, data);
        Ok(())
    }

    /// 注册/替换插件编辑区域（同维度同 id 覆盖，对齐 v4 `register_region`）。
    pub(super) fn register_edit_region(&self, region: EditRegion) {
        let Some(dimension) = dimension::normalize(&region.dimension) else {
            return;
        };
        let mut region = region;
        region.dimension = dimension.clone();
        self.edit_regions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((dimension, region.id.clone()), region);
    }

    pub(super) fn regions_at(&self, dimension: &str, x: i32, y: i32, z: i32) -> Vec<EditRegion> {
        let Some(normalized) = dimension::normalize(dimension) else {
            return Vec::new();
        };
        self.edit_regions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .values()
            .filter(|region| {
                region.dimension == normalized
                    && x >= region.min_x
                    && x <= region.max_x
                    && y >= region.min_y
                    && y <= region.max_y
                    && z >= region.min_z
                    && z <= region.max_z
            })
            .cloned()
            .collect()
    }

    /// 玩家是否可破坏该坐标方块：自定义维度默认只读，仅允许显式 `allow_player_break=true` 区域；
    /// 任一包含区域 `allow_player_break=false` 时一律拒绝（最保守）。
    pub(super) fn player_can_break(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        let Some(normalized) = dimension::normalize(dimension) else {
            return false;
        };
        let regions = self.regions_at(&normalized, x, y, z);
        if regions.iter().any(|r| !r.allow_player_break) {
            return false;
        }
        if !dimension::is_vanilla(&normalized) {
            return regions.iter().any(|r| r.allow_player_break);
        }
        true
    }

    /// 玩家是否可在该坐标放置方块：与 `player_can_break` 对称，使用 `allow_player_place`。
    pub(super) fn player_can_place(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        let Some(normalized) = dimension::normalize(dimension) else {
            return false;
        };
        let regions = self.regions_at(&normalized, x, y, z);
        if regions.iter().any(|r| !r.allow_player_place) {
            return false;
        }
        if !dimension::is_vanilla(&normalized) {
            return regions.iter().any(|r| r.allow_player_place);
        }
        true
    }

    /// 插件是否可写入该坐标方块：默认允许，仅当包含区域显式 `allow_plugin_write=false` 时拒绝。
    pub(super) fn plugin_can_write(&self, dimension: &str, x: i32, y: i32, z: i32) -> bool {
        !self
            .regions_at(dimension, x, y, z)
            .iter()
            .any(|r| !r.allow_plugin_write)
    }

    /// 将一个标脏区块同步写回该维度 `.mca`（仅在 `flush_dirty_chunks` 中调用）。
    pub(super) fn persist_chunk_now(&self, dimension: &str, cx: i32, cz: i32) -> bool {
        if self.effective_save_dir().is_none() {
            return false;
        }
        let Some(dimension) = dimension::normalize(dimension) else {
            return false;
        };
        let Some(bytes) = self.with_chunk_mut(&dimension, cx, cz, |chunk| {
            if !chunk.dirty {
                return None;
            }
            let Ok(bytes) = chunk.to_nbt_bytes(self.registry) else {
                return None;
            };
            chunk.dirty = false;
            Some(bytes)
        }) else {
            return false;
        };
        self.write_chunk_nbt(&dimension, cx, cz, &bytes)
    }

    /// 把已编码的 26.4.1 命名 NBT 写入该维度 `.mca`（磁盘写保持串行，避免同文件竞态）。
    pub(super) fn write_chunk_nbt(&self, dimension: &str, cx: i32, cz: i32, bytes: &[u8]) -> bool {
        let Some(save) = self.effective_save_dir() else {
            return false;
        };
        let Some(dimension) = dimension::normalize(dimension) else {
            return false;
        };
        // 最后一道隔离闸门：调试模式必须已经重定向到独立 debug 根，
        // 否则绝不允许把 void 空白区块写进正式主世界 `region/r.x.z.mca`。
        let editor_mode = self.test_world_editor.load(Ordering::Relaxed);
        if editor_mode
            && !Self::is_debug_editor_save_root(&save)
        {
            log::warn!(
                "[qexed_play_world] refuse chunk write to non-isolated save dir in test world editor mode"
            );
            return false;
        }
        // 注意：自定义区块源（如微型世界 void 夹具）允许在显式存档目录中持久化编辑；
        // 调试世界隔离由上面的 `editor_mode` 闸门与 `effective_save_dir()` 重定向保证，
        // 禁止在此按「非原版地形」一刀切拦截，否则存档卸载/重载会丢失玩家编辑。
        let region = qexed_world::region::region_path(
            &dimension::region_dir(&save, &dimension),
            cx,
            cz,
        );
        let local_x = cx.rem_euclid(32);
        let local_z = cz.rem_euclid(32);
        qexed_world::region::write_chunk(&region, local_x, local_z, bytes).is_ok()
    }

    /// 扫描内存区块缓存中的 `dirty` 标记并批量刷盘；编辑热路径不触碰本函数。
    /// 由定时持久化线程、区块卸载与 `on_exit` 调用；内存表示与 `.mca` 结构解耦。
    pub fn flush_dirty_chunks(&self) -> usize {
        if self.effective_save_dir().is_none() {
            return 0;
        }
        let mut batch: Vec<(String, i32, i32)> = Vec::new();
        for shard in &self.chunks {
            let guard = shard.lock().unwrap_or_else(|e| e.into_inner());
            for (key, data) in guard.iter() {
                if data.dirty {
                    batch.push(key.clone());
                }
            }
        }
        if batch.len() <= 1 {
            let mut written = 0;
            for (dimension, cx, cz) in batch {
                if self.persist_chunk_now(&dimension, cx, cz) {
                    written += 1;
                }
            }
            return written;
        }
        // Folia 式按区域并行编码 NBT；编码完成后按区域顺序串行落盘（避免同 .mca 文件并发写）。
        let registry = self.registry;
        let tasks = batch
            .into_iter()
            .filter_map(|(dimension, cx, cz)| {
                let arc = self.chunk_arc(&dimension, cx, cz)?;
                if !arc.dirty {
                    return None;
                }
                Some((
                    region::RegionCoord::of(&dimension, cx, cz),
                    move || (dimension, cx, cz, arc.to_nbt_bytes(registry)),
                ))
            })
            .collect();
        let encoded = self.region_scheduler.run_regions(tasks);
        let mut written = 0;
        for (_region, (dimension, cx, cz, encoded)) in encoded {
            let Ok(bytes) = encoded else {
                continue;
            };
            let cleared = self
                .with_chunk_mut(&dimension, cx, cz, |chunk| {
                    if chunk.dirty {
                        chunk.dirty = false;
                        Some(())
                    } else {
                        None
                    }
                })
                .is_some();
            if cleared && self.write_chunk_nbt(&dimension, cx, cz, &bytes) {
                written += 1;
            }
        }
        written
    }

    /// 当前待持久化区块数量（测试/观测使用）。
    /// 当前内存中尚未落盘的区块数量（扫描 `ChunkData::dirty`）。
    pub fn dirty_chunk_count(&self) -> usize {
        let mut count = 0;
        for shard in &self.chunks {
            let guard = shard.lock().unwrap_or_else(|e| e.into_inner());
            count += guard.values().filter(|data| data.dirty).count();
        }
        count
    }

    /// 将尚未发送且未排队的区块交给后台工作线程生成。
    ///
    /// 票据按 `(dimension, coord)` 全局去重：多个玩家需要同一区块时只生成/编码一次，
    /// 完成后向所有等待者扇出。
    pub(super) fn enqueue_for(&self, uuid: &Uuid, dimension: &str, coords: &[(i32, i32)]) {
        let mut queue = self.work.inner.lock().unwrap_or_else(|e| e.into_inner());
        let mut added = false;
        for &coord in coords {
            let key = (dimension.to_string(), coord);
            if let Some(waiters) = queue.queued.get_mut(&key) {
                waiters.insert(*uuid);
            } else if let Some(waiters) = queue.inflight.get_mut(&key) {
                waiters.insert(*uuid);
            } else {
                queue.queued.insert(key.clone(), HashSet::from([*uuid]));
                queue.queue.push_back(key);
                added = true;
            }
        }
        drop(queue);
        if added {
            self.work.cond.notify_all();
        }
    }

    /// 读取主世界方块状态。
    pub fn get_block(&self, x: i32, y: i32, z: i32) -> Option<u32> {
        self.get_block_in(OVERWORLD, x, y, z)
    }

    /// 读取指定维度方块状态。
    pub fn get_block_in(&self, dimension: &str, x: i32, y: i32, z: i32) -> Option<u32> {
        let dimension = dimension::normalize(dimension)?;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk_in(&dimension, cx, cz).ok()?;
        self.chunk_arc(&dimension, cx, cz)?
            .block(x.rem_euclid(16), y, z.rem_euclid(16))
    }

    /// 只读已缓存区块的方块，不触发同步区块加载/生成（移动热路径避免阻塞）。
    pub fn get_block_cached(&self, dimension: &str, x: i32, y: i32, z: i32) -> Option<u32> {
        let dimension = dimension::normalize(dimension)?;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk_arc(&dimension, cx, cz)?
            .block(x.rem_euclid(16), y, z.rem_euclid(16))
    }

    /// 修改主世界方块并返回修改前的值（启用存档时立即写回 `.mca`）。
    pub fn set_block(&self, x: i32, y: i32, z: i32, state_id: u32) -> Option<u32> {
        self.set_block_in(OVERWORLD, x, y, z, state_id)
    }

    /// 修改指定维度方块并返回修改前的值（启用存档时立即写回该维度 `.mca`）。
    pub fn set_block_in(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
    ) -> Option<u32> {
        let prev = self.set_block_in_inner(dimension, x, y, z, state_id, true);
        if prev.is_some() {
            let redstone_only = prev
                .and_then(|id| self.registry.block_state_name(id))
                .zip(self.registry.block_state_name(state_id))
                .is_some_and(|(a, b)| redstone_only_state_change(a, b));
            if !redstone_only {
                // 仅当原方块被破坏（变为空气）时触发邻域支撑失效检查：
                // 纯放置/同方块状态切换（如拉杆 powered 翻转）不做支撑检查，
                // 保持既有 set_block 搭建语义；破坏支撑则按原版让附着方块掉落。
                if prev != Some(AIR_STATE_ID as u32) && state_id == AIR_STATE_ID as u32 {
                    self.refresh_shape_neighbors_with_support_check(dimension, x, y, z);
                } else {
                    self.refresh_shape_neighbors(dimension, x, y, z);
                }
            }
            // 任何方块变化都可能改变邻域红石粉连接/功率与受电方块状态：
            // 入队自身与 6 邻域（O(1) 有界去重队列），避免仅在新方块是信号源时才更新。
            if prev != Some(state_id) {
                self.enqueue_redstone(dimension, x, y, z);
            }
            // 26.4.1 `DoorBlock` / `DoublePlantBlock.preventDropFromBottomPart`：
            // 门为双格方块，破坏任一半格时另一半格一并变为空气（仅下半格掉落门物品）。
            if let Some(prev_name) = prev.and_then(|id| self.registry.block_state_name(id))
                && let Some(lower_half_broken) = tools::door_companion_half(prev_name)
                && !self
                    .registry
                    .block_state_name(state_id)
                    .and_then(tools::door_companion_half)
                    .is_some()
            {
                let companion_y = if lower_half_broken { y + 1 } else { y - 1 };
                let expected_half = if lower_half_broken { "upper" } else { "lower" };
                if let Some(companion_id) = self.get_block_in(dimension, x, companion_y, z)
                    && self
                        .registry
                        .block_state_name(companion_id)
                        .is_some_and(|name| {
                            let (base, props) = redstone::parse_state_name(name);
                            base.ends_with("_door") && props.get("half") == Some(&expected_half)
                        })
                    && self
                        .set_block_in_inner(
                            dimension,
                            x,
                            companion_y,
                            z,
                            AIR_STATE_ID as u32,
                            false,
                        )
                        .is_some()
                {
                    self.refresh_shape_neighbors(dimension, x, companion_y, z);
                    let frame = (
                        PACKET_BLOCK_UPDATE,
                        block_update_payload((x, companion_y, z), AIR_STATE_ID as u32),
                    );
                    self.broadcast_except_in(&Uuid::nil(), Some(dimension), &[frame]);
                }
            }
            // 方块行为 `on_neighbor_changed` 分发入口：6 邻域按确定性顺序通知，
            // 注册表为空时仅一次 AtomicBool 读早退，零行为变化。
            if prev != Some(state_id)
                && self.has_block_behaviors()
                && let Some(_guard) = super::interact::BehaviorDispatchGuard::enter()
            {
                let tick = self.world_tick.load(Ordering::Relaxed);
                for (dx, dy, dz) in [
                    (0, 0, -1),
                    (0, 0, 1),
                    (-1, 0, 0),
                    (1, 0, 0),
                    (0, 1, 0),
                    (0, -1, 0),
                ] {
                    let (nx, ny, nz) = (x + dx, y + dy, z + dz);
                    let Some(neighbor_state) = self.get_block_in(dimension, nx, ny, nz) else {
                        continue;
                    };
                    let Some(base) = super::interact::behavior_context(
                        self,
                        dimension,
                        nx,
                        ny,
                        nz,
                        neighbor_state,
                        tick,
                        tick ^ ((x as u64) << 32) ^ ((z as u64) << 16),
                    ) else {
                        continue;
                    };
                    let Some(neighbor) =
                        self.core_block_address(dimension, x, y, z)
                    else {
                        continue;
                    };
                    let frames = self.dispatch_neighbor_changed(&NeighborChangedEvent {
                        base,
                        neighbor,
                        neighbor_state_id: state_id,
                        from: behavior_neighbor_direction(dx, dy, dz),
                    });
                    super::interact::broadcast_behavior_frames(self, dimension, &frames);
                }
            }
        }
        prev
    }

    fn set_block_in_inner(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        state_id: u32,
        _refresh: bool,
    ) -> Option<u32> {
        let dimension = dimension::normalize(dimension)?;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        self.chunk_in(&dimension, cx, cz).ok()?;
        let region = region::RegionCoord::of(&dimension, cx, cz);
        let prev = Some(self.region_locks.with_regions(&[region], || {
            self.with_chunk_mut(&dimension, cx, cz, |chunk| {
                let lx = x.rem_euclid(16);
                let lz = z.rem_euclid(16);
                let prev = chunk.block(lx, y, lz)?;
                if chunk.set_block_raw(lx, y, lz, state_id) {
                    if state_id == AIR_STATE_ID as u32 {
                        chunk.remove_block_entity(x, y, z);
                    } else if chunk.block_entity_at(x, y, z).is_none()
                        && let Some(name) = self.registry.block_state_name(state_id)
                        && let Some(entity) = BlockEntity::for_block_state(x, y, z, name)
                    {
                        chunk.set_block_entity(entity);
                    }
                    Some(prev)
                } else {
                    None
                }
            })
        })?);
        if let Some(prev_state) = prev {
            // 红石功率/连接位变化不改变方块形状与光照，跳过逐次增量光重算（高频红石热路径）。
            let redstone_only = self
                .registry
                .block_state_name(prev_state)
                .zip(self.registry.block_state_name(state_id))
                .is_some_and(|(a, b)| redstone_only_state_change(a, b));
            if !redstone_only {
                self.apply_block_light_update(&dimension, x, y, z, prev_state, state_id);
            }
            if let Some(name) = self.registry.block_state_name(state_id) {
                let (base, props) = redstone::parse_state_name(name);
                if redstone::is_wire_or_source(base, &props) || redstone::is_powered_consumer(base) {
                    self.enqueue_redstone(&dimension, x, y, z);
                }
            }
            let new_fluid = self
                .registry
                .block_state_name(state_id)
                .and_then(fluid::fluid_state_at)
                .is_some();
            let prev_fluid = prev
                .and_then(|id| self.registry.block_state_name(id))
                .and_then(fluid::fluid_state_at)
                .is_some();
            if new_fluid {
                self.enqueue_fluid(&dimension, x, y, z);
            } else if prev_fluid {
                // 流体被移除：让相邻流动方块在下一 tick 重新评估是否消散。
                self.enqueue_fluid_neighbors(&dimension, x, y, z);
            } else {
                // 非流体方块放置/破坏（阻挡、蓝冰、灵魂土等）会触发邻格 LiquidBlock
                // 的 neighborChanged/updateShape：仅当附近确实存在流体时排队。
                let adjacent_fluid = fluid::NEIGHBORS.iter().any(|&(dx, dy, dz)| {
                    self.get_block_in(&dimension, x + dx, y + dy, z + dz)
                        .and_then(|id| self.registry.block_state_name(id))
                        .and_then(fluid::fluid_state_at)
                        .is_some()
                });
                if adjacent_fluid {
                    self.enqueue_fluid_neighbors(&dimension, x, y, z);
                }
            }
            let fire_key = (dimension.to_string(), x, y, z);
            let is_fire = self
                .registry
                .block_state_name(state_id)
                .is_some_and(|name| fire::fire_age(name).is_some());
            let was_fire = prev
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|name| fire::fire_age(name).is_some());
            if is_fire {
                self.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(fire_key);
            } else if was_fire {
                self.fires
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&fire_key);
            }
        }
        prev
    }


    /// 方块光照属性变化后按局部区域增量重算天空光/方块光，向已加载该区块的客户端广播
    /// `light_update`；属性未变（如石头↔泥土）直接返回，避免编辑热路径无效计算。
    fn apply_block_light_update(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        prev_state: u32,
        next_state: u32,
    ) {
        if !crate::light::light_props_changed(prev_state, next_state) {
            return;
        }
        let min_cx = (x - 16).div_euclid(16);
        let max_cx = (x + 16).div_euclid(16);
        let min_cz = (z - 16).div_euclid(16);
        let max_cz = (z + 16).div_euclid(16);
        let nx = (max_cx - min_cx + 1) as usize;
        let nz = (max_cz - min_cz + 1) as usize;
        let mut grid: Vec<Option<Arc<ChunkData>>> = Vec::with_capacity(nx * nz);
        for cz in min_cz..=max_cz {
            for cx in min_cx..=max_cx {
                grid.push(self.chunk_arc(dimension, cx, cz));
            }
        }
        let slot_of = |bx: i32, bz: i32| -> Option<usize> {
            let cx = bx.div_euclid(16);
            let cz = bz.div_euclid(16);
            if cx < min_cx || cx > max_cx || cz < min_cz || cz > max_cz {
                return None;
            }
            Some((cz - min_cz) as usize * nx + (cx - min_cx) as usize)
        };
        let get_block = |bx: i32, by: i32, bz: i32| -> u32 {
            if !(MIN_Y..MIN_Y + crate::codec::CHUNK_HEIGHT).contains(&by) {
                return AIR_STATE_ID as u32;
            }
            let Some(slot) = slot_of(bx, bz) else {
                return crate::light::UNLOADED_STATE;
            };
            let Some(chunk) = grid[slot].as_deref() else {
                return crate::light::UNLOADED_STATE;
            };
            chunk
                .block(bx.rem_euclid(16), by, bz.rem_euclid(16))
                .unwrap_or(crate::light::UNLOADED_STATE)
        };
        let get_sky = |bx: i32, by: i32, bz: i32| -> u8 {
            if by >= MIN_Y + crate::codec::CHUNK_HEIGHT {
                return crate::light::MAX_LIGHT;
            }
            if by < MIN_Y {
                return 0;
            }
            let Some(slot) = slot_of(bx, bz) else {
                return 0;
            };
            let Some(chunk) = grid[slot].as_deref() else {
                return 0;
            };
            crate::codec::chunk_index(bx.rem_euclid(16), by, bz.rem_euclid(16))
                .and_then(|index| chunk.sky_light.get(index).copied())
                .unwrap_or(0)
        };
        let get_block_light = |bx: i32, by: i32, bz: i32| -> u8 {
            if !(MIN_Y..MIN_Y + crate::codec::CHUNK_HEIGHT).contains(&by) {
                return 0;
            }
            let Some(slot) = slot_of(bx, bz) else {
                return 0;
            };
            let Some(chunk) = grid[slot].as_deref() else {
                return 0;
            };
            crate::codec::chunk_index(bx.rem_euclid(16), by, bz.rem_euclid(16))
                .and_then(|index| chunk.block_light.get(index).copied())
                .unwrap_or(0)
        };

        let old_damp = crate::light::light_dampening(prev_state);
        let new_damp = crate::light::light_dampening(next_state);
        let sky_changes = if old_damp != new_damp {
            crate::light::recompute_sky_light_edit(
                x,
                y,
                z,
                prev_state,
                next_state,
                get_block,
                get_sky,
            )
        } else {
            Vec::new()
        };
        let block_changes = crate::light::recompute_block_light_edit(
            x,
            y,
            z,
            prev_state,
            next_state,
            get_block,
            get_block_light,
        );
        if sky_changes.is_empty() && block_changes.is_empty() {
            return;
        }
        let mut per_slot: Vec<(Vec<crate::light::LightChange>, Vec<crate::light::LightChange>)> =
            vec![(Vec::new(), Vec::new()); grid.len()];
        for change in sky_changes {
            if let Some(slot) = slot_of(change.x, change.z)
                && grid[slot].is_some()
            {
                per_slot[slot].0.push(change);
            }
        }
        for change in block_changes {
            if let Some(slot) = slot_of(change.x, change.z)
                && grid[slot].is_some()
            {
                per_slot[slot].1.push(change);
            }
        }
        let mut updates: Vec<((i32, i32), Vec<u8>)> = Vec::new();
        for (slot, (sky_list, block_list)) in per_slot.into_iter().enumerate() {
            if sky_list.is_empty() && block_list.is_empty() {
                continue;
            }
            let cx = min_cx + (slot % nx) as i32;
            let cz = min_cz + (slot / nx) as i32;
            let mut changed_sky = [false; crate::codec::SECTION_COUNT];
            let mut changed_block = [false; crate::codec::SECTION_COUNT];
            let applied = self
                .with_chunk_mut(dimension, cx, cz, |chunk| {
                    for change in &sky_list {
                        let local_x = change.x.rem_euclid(16);
                        let local_z = change.z.rem_euclid(16);
                        let idx = crate::codec::chunk_index(local_x, change.y, local_z)?;
                        chunk.sky_light[idx] = change.level;
                        let section = ((change.y - MIN_Y) / 16) as usize;
                        changed_sky[section] = true;
                    }
                    for change in &block_list {
                        let local_x = change.x.rem_euclid(16);
                        let local_z = change.z.rem_euclid(16);
                        let idx = crate::codec::chunk_index(local_x, change.y, local_z)?;
                        chunk.block_light[idx] = change.level;
                        let section = ((change.y - MIN_Y) / 16) as usize;
                        changed_block[section] = true;
                    }
                    Some(())
                })
                .is_some();
            if !applied {
                continue;
            }
            let Some(chunk) = self.chunk_arc(dimension, cx, cz) else {
                continue;
            };
            if let Some(payload) = crate::codec::light_update_payload(
                cx,
                cz,
                &chunk.sky_light,
                &chunk.block_light,
                &changed_sky,
                &changed_block,
            ) {
                updates.push(((cx, cz), payload));
            }
        }
        if !updates.is_empty() {
            self.broadcast_light_updates(dimension, &updates);
        }
    }

    /// 方块变更后刷新邻域（26.4.1 `updateShape` 语义）：
    /// 1) 支撑失效的附着方块（红石粉/铁轨/火把/拉杆/花/门/床等）按原版移除并掉落
    ///    （仅在原方块被移除/替换时检查，即 `support_check`；纯新增方块不破坏
    ///    既有 set_block 搭建语义）；
    /// 2) 连接类方块（墙/栅栏/玻璃板/栅栏门/红石粉）按邻域重算连接属性；
    /// 3) BFS 有界扩散（上限 512 节点，红石粉优先），连锁支撑失效收敛且不递归/不死循环。
    fn refresh_shape_neighbors(&self, dimension: &str, x: i32, y: i32, z: i32) {
        self.refresh_shape_neighbors_inner(dimension, x, y, z, false)
    }

    fn refresh_shape_neighbors_with_support_check(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
    ) {
        self.refresh_shape_neighbors_inner(dimension, x, y, z, true)
    }

    fn refresh_shape_neighbors_inner(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        support_check: bool,
    ) {
        const MAX_NODES: usize = 512;
        let mut frames = ReplyFrames::new();
        let getter = |gx: i32, gy: i32, gz: i32| -> Option<String> {
            self.get_block_in(dimension, gx, gy, gz)
                .and_then(|id| self.registry.block_state_name(id))
                .map(str::to_string)
        };
        let is_wire_pos = |p: (i32, i32, i32)| -> bool {
            self.get_block_in(dimension, p.0, p.1, p.2)
                .and_then(|id| self.registry.block_state_name(id))
                .is_some_and(|name| {
                    redstone::is_redstone_wire(redstone::parse_state_name(name).0)
                })
        };
        let mut queue: std::collections::VecDeque<((i32, i32, i32), (i32, i32))> =
            std::collections::VecDeque::new();
        let mut queued: std::collections::HashSet<(i32, i32, i32)> =
            std::collections::HashSet::new();
        // 红石粉优先（连接重算必须先于支撑/其他节点被截断）。
        let push = |queue: &mut std::collections::VecDeque<((i32, i32, i32), (i32, i32))>,
                        queued: &mut std::collections::HashSet<(i32, i32, i32)>,
                        p: (i32, i32, i32),
                        from: (i32, i32)| {
            if queued.insert(p) {
                if is_wire_pos(p) {
                    queue.push_front((p, from));
                } else {
                    queue.push_back((p, from));
                }
            }
        };
        push(&mut queue, &mut queued, (x, y, z), (x, z));
        let mut processed = 0_usize;
        while let Some(((cx, cy, cz), (fx, fz))) = queue.pop_front() {
            if processed >= MAX_NODES {
                break;
            }
            processed += 1;
            let Some(state) = self.get_block_in(dimension, cx, cy, cz) else {
                continue;
            };
            let Some(name) = self.registry.block_state_name(state) else {
                continue;
            };
            // 支撑失效 → 按原版移除并生成掉落物（`updateShape`/`canSurvive=false` → AIR）。
            // 仅在原方块被移除/替换触发的刷新中检查（纯放置不破坏既有搭建语义）。
            if support_check
                && !tools::can_survive_at(&getter, (cx, cy, cz), name)
                && self
                    .set_block_in_inner(dimension, cx, cy, cz, AIR_STATE_ID as u32, false)
                    .is_some()
            {
                let prev_state = state;
                self.apply_block_light_update(dimension, cx, cy, cz, prev_state, AIR_STATE_ID as u32);
                self.enqueue_redstone(dimension, cx, cy, cz);
                frames.push((
                    PACKET_BLOCK_UPDATE,
                    block_update_payload((cx, cy, cz), AIR_STATE_ID as u32),
                ));
                if let Some(item) =
                    crate::player::drop_item_for_block_state(self.registry, prev_state)
                {
                    let entity_id = self.dropped_items.allocate_id();
                    let drop = crate::drops::DroppedItem {
                        entity_id,
                        uuid: crate::drops::DropStore::stable_uuid(entity_id),
                        dimension: dimension.to_string(),
                        stack: {
                            let mut stack = crate::player::ItemStack::empty();
                            stack.item = item;
                            stack.count = 1;
                            stack
                        },
                        x: f64::from(cx) + 0.5,
                        y: f64::from(cy) + 0.5,
                        z: f64::from(cz) + 0.5,
                        age_ticks: 0,
                        on_ground: false,
                        motion: (0.0, 0.05, 0.0),
                    };
                    let spawn = drop.spawn_frames();
                    frames.extend(spawn.iter().cloned());
                    self.dropped_items.insert(drop);
                }
                for (dx, dy, dz) in redstone::NEIGHBORS {
                    push(&mut queue, &mut queued, (cx + dx, cy + dy, cz + dz), (cx, cz));
                }
                // 26.4.1 `updateNeighborsOfNeighboringWires`/`checkCornerChangeAt`：
                // 红石粉变化还会影响水平邻居的上/下格红石粉（爬坡连接）。
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    push(&mut queue, &mut queued, (cx + dx, cy + 1, cz + dz), (cx, cz));
                    push(&mut queue, &mut queued, (cx + dx, cy - 1, cz + dz), (cx, cz));
                }
                continue;
            }
            // 连接/附着属性重算（含红石粉四向连接与栅栏门 in_wall）。
            let trigger = (cx - fx, cz - fz);
            if let Some(next) =
                self.recomputed_connection_state(dimension, cx, cy, cz, name, trigger)
                && next != state
                && self
                    .set_block_in_inner(dimension, cx, cy, cz, next, false)
                    .is_some()
            {
                frames.push((PACKET_BLOCK_UPDATE, block_update_payload((cx, cy, cz), next)));
                // 连接属性变化会改变红石粉的定向输出（getSignal），
                // 重新入队让邻域受电方块/红石粉在下一轮重算功率与 lit/powered。
                self.enqueue_redstone(dimension, cx, cy, cz);
            }
            for (dx, dy, dz) in redstone::NEIGHBORS {
                push(&mut queue, &mut queued, (cx + dx, cy + dy, cz + dz), (cx, cz));
            }
            if redstone::is_redstone_wire(redstone::parse_state_name(name).0) {
                for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                    push(&mut queue, &mut queued, (cx + dx, cy + 1, cz + dz), (cx, cz));
                    push(&mut queue, &mut queued, (cx + dx, cy - 1, cz + dz), (cx, cz));
                }
            }
        }
        if !frames.is_empty() {
            self.broadcast_except_in(&Uuid::nil(), Some(dimension), &frames);
        }
    }

    /// 依据 6 邻域重算连接类方块的属性状态；非连接类返回 `None`。
    fn recomputed_connection_state(
        &self,
        dimension: &str,
        x: i32,
        y: i32,
        z: i32,
        name: &str,
        trigger: (i32, i32),
    ) -> Option<u32> {
        let (base, props) = redstone::parse_state_name(name);
        let dirs = [
            ("north", 0, 0, -1),
            ("south", 0, 0, 1),
            ("east", 1, 0, 0),
            ("west", -1, 0, 0),
        ];
        let neighbor_state = |dim: &str, nx: i32, ny: i32, nz: i32| -> String {
            self.get_block_in(dim, nx, ny, nz)
                .and_then(|id| self.registry.block_state_name(id))
                .map(str::to_string)
                .unwrap_or_default()
        };
        // 26.4.1 红石粉连接属性按 `getConnectionState`/`getConnectingSide` 精确重算：
        // 邻居（任何方块）变化时立即更新连接，与放置时的初始状态保持一致。
        if base == "minecraft:redstone_wire" {
            let power = props
                .get("power")
                .and_then(|value| value.parse::<u8>().ok())
                .unwrap_or(0);
            return redstone::wire_state_from_getter(
                self.registry,
                name,
                power,
                x,
                y,
                z,
                |nx, ny, nz| {
                    let state = neighbor_state(dimension, nx, ny, nz);
                    (!state.is_empty()).then_some(state)
                },
            );
        }
        // 栅栏门 `in_wall`：26.4.1 `FenceGateBlock.updateShape` 仅在触发方向位于
        // 门朝向的垂直轴（facing.getClockWise().getAxis()）时重算，取左右两侧墙。
        if is_fence_gate(base) && props.contains_key("in_wall") {
            let facing = props.get("facing").copied().unwrap_or("north");
            let facing_axis = match facing {
                "north" | "south" => "z",
                _ => "x",
            };
            let trigger_axis = match trigger {
                (0, 0) => return None, // 自身变化（如 open 切换）不重算 in_wall
                (1, _) | (-1, _) => "x",
                _ => "z",
            };
            if facing_axis == trigger_axis {
                return None;
            }
            let in_wall = match facing {
                "north" | "south" => {
                    let west = neighbor_state(dimension, x - 1, y, z);
                    let east = neighbor_state(dimension, x + 1, y, z);
                    is_wall(redstone::parse_state_name(&west).0)
                        || is_wall(redstone::parse_state_name(&east).0)
                }
                _ => {
                    let north = neighbor_state(dimension, x, y, z - 1);
                    let south = neighbor_state(dimension, x, y, z + 1);
                    is_wall(redstone::parse_state_name(&north).0)
                        || is_wall(redstone::parse_state_name(&south).0)
                }
            };
            let value = if in_wall { "true" } else { "false" };
            if props.get("in_wall").copied() == Some(value) {
                return None;
            }
            return redstone::state_id_with_props(self.registry, name, &[("in_wall", value)]);
        }
        let wall_self = is_wall(base);
        let fence_self = is_fence(base);
        let pane_self = is_bar_or_pane(base);
        if !wall_self && !fence_self && !pane_self {
            return None;
        }
        let above_name = if wall_self {
            neighbor_state(dimension, x, y + 1, z)
        } else {
            String::new()
        };
        let (above_base, _) = redstone::parse_state_name(&above_name);
        let mut changes: Vec<(&str, &str)> = Vec::new();
        let mut wall_sides: [&str; 4] = ["none", "none", "none", "none"];
        for (index, (key, dx, _, dz)) in dirs.iter().enumerate() {
            let nb_name = neighbor_state(dimension, x + dx, y, z + dz);
            let (nb_base, nb_props) = redstone::parse_state_name(&nb_name);
            let dir_to_nb = match *key {
                "north" => "north",
                "south" => "south",
                "east" => "east",
                _ => "west",
            };
            let value = if wall_self {
                if is_wall(nb_base) {
                    "tall"
                } else if wall_connects_to(nb_base, &nb_props, dir_to_nb) {
                    if is_bar_or_pane(nb_base) && !tools::is_full_cube_block(above_base) {
                        "tall"
                    } else {
                        "low"
                    }
                } else {
                    "none"
                }
            } else if fence_self {
                if fence_connects_to(base, nb_base, &nb_props, dir_to_nb) {
                    "true"
                } else {
                    "false"
                }
            } else if pane_connects_to(nb_base) {
                "true"
            } else {
                "false"
            };
            if wall_self {
                wall_sides[index] = value;
            }
            if props.contains_key(*key) {
                changes.push((key, value));
            }
        }
        if wall_self {
            // 26.4.1 `WallBlock.shouldRaisePost`：上方墙中心柱、角落/死胡同柱形侧边、
            // 或上方 WALL_POST_OVERRIDE（旗帜/压力板/火把/告示牌/红石线）覆盖时 up=true。
            let (above_base, above_props) = redstone::parse_state_name(&above_name);
            let above_wall_post = is_wall(above_base) && above_props.get("up") == Some(&"true");
            let north_none = wall_sides[0] == "none";
            let south_none = wall_sides[1] == "none";
            let east_none = wall_sides[2] == "none";
            let west_none = wall_sides[3] == "none";
            let post_like = (north_none && south_none && east_none && west_none)
                || (north_none != south_none)
                || (east_none != west_none);
            let straight_tall = (wall_sides[0] == "tall" && wall_sides[1] == "tall")
                || (wall_sides[2] == "tall" && wall_sides[3] == "tall");
            let up = above_wall_post
                || post_like
                || (!straight_tall
                    && (is_wall_post_override(above_base)
                        || tools::is_full_cube_block(above_base)));
            if props.contains_key("up") {
                changes.push(("up", if up { "true" } else { "false" }));
            }
        }
        if changes.is_empty() {
            return None;
        }
        redstone::state_id_with_props(self.registry, name, &changes)
    }

    /// 并行预热指定区块到缓存（仅填充 `chunks`，不下发客户端帧、不改会话 `sent`）。
    /// 供服务端提前预热出生区/活动区域，避免玩家移动或方块编辑热路径触发同步地形生成。
    pub fn prewarm_chunks_parallel(
        &self,
        dimension: &str,
        coords: &[(i32, i32)],
        workers: usize,
    ) -> usize {
        let Some(dim) = dimension::normalize(dimension) else {
            return 0;
        };
        let unique: HashSet<(i32, i32)> = coords.iter().copied().collect();
        let list: Vec<(i32, i32)> = unique
            .into_iter()
            .filter(|&(cx, cz)| self.chunk_arc(&dim, cx, cz).is_none())
            .collect();
        if list.is_empty() {
            return 0;
        }
        let workers = workers.max(1).min(list.len());
        let per = list.len().div_ceil(workers);
        std::thread::scope(|scope| {
            let handles: Vec<_> = list
                .chunks(per)
                .map(|slice| {
                    scope.spawn(|| {
                        slice
                            .iter()
                            .filter(|&&(cx, cz)| self.chunk_in(&dim, cx, cz).is_ok())
                            .count()
                    })
                })
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().unwrap_or(0))
                .sum()
        })
    }

    /// 高速实体碰撞查询：完整区块命中走快路径；否则只解码目标高度段的稀疏切片，
    /// 不构造 `ChunkData`、不写入主区块缓存、不入客户端流送队列。
    /// 命中/停下后由正常区块流送按需补全完整区块。
    pub fn collision_block(&self, dimension: &str, x: i32, y: i32, z: i32) -> Option<u32> {
        let dim = dimension::normalize(dimension)?;
        let cx = x.div_euclid(16);
        let cz = z.div_euclid(16);
        if let Some(chunk) = self.chunk_arc(&dim, cx, cz) {
            return chunk.block(x.rem_euclid(16), y, z.rem_euclid(16));
        }
        let section_y = y >> 4;
        let section = self.sparse_chunks.section(
            &dim,
            cx,
            cz,
            section_y,
            || {
                let editor_mode = self.test_world_editor.load(Ordering::Relaxed);
                let base_isolated = self
                    .save_dir
                    .as_deref()
                    .is_some_and(Self::is_debug_editor_save_root);
                if let Some(save) = self.effective_save_dir()
                    && (!editor_mode || base_isolated)
                    && let Ok(Some(bytes)) = self.read_disk_chunk(&save, &dim, cx, cz)
                {
                    return Some(bytes);
                }
                if !dimension::is_vanilla(&dim) {
                    return None;
                }
                self.core.generate_chunk_in(&dim, cx, cz).ok()
            },
            self.registry,
        )?;
        section.block(x.rem_euclid(16), y, z.rem_euclid(16))
    }

    pub fn sparse_chunk_count(&self) -> usize {
        self.sparse_chunks.len()
    }
}
