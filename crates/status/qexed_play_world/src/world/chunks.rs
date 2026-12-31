//! 区块分片缓存、加载/淘汰/持久化与方块读写（`PlayWorld` 分片实现，零行为变更）。

use super::*;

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

    /// 单飞保护内的实际加载路径：存档优先，其次自定义维度 void / 区块引擎生成。
    pub(super) fn load_chunk_in(&self, dimension: &str, cx: i32, cz: i32) -> Result<(), String> {
        let dimension = dimension.to_string();
        if let Some(save) = &self.save_dir {
            let region = qexed_world::region::region_path(
                &dimension::region_dir(save, &dimension),
                cx,
                cz,
            );
            let local_x = cx.rem_euclid(32);
            let local_z = cz.rem_euclid(32);
            if let Ok(Some(bytes)) = qexed_world::region::read_chunk(&region, local_x, local_z)
                && let Ok(data) = ChunkData::from_nbt(&bytes, self.registry) {
                    self.insert_chunk(&dimension, cx, cz, data);
                    return Ok(());
                }
        }
        // 自定义维度为插件通过 `world_set_blocks` 自建的纯 void 场馆：不调用区块引擎，
        // 避免回退 Overworld 地形生成（地下深板岩洞/临时生成区块超时）。
        // 存档优先、按维度分隔的缓存与脏区块持久化路径保持原样。
        if !dimension::is_vanilla(&dimension) {
            self.insert_chunk(&dimension, cx, cz, ChunkData::void(cx, cz, self.registry));
            return Ok(());
        }
        let nbt = self.core.generate_chunk_in(&dimension, cx, cz)?;
        let data = ChunkData::from_nbt(&nbt, self.registry)?;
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

    /// 标记区块为待持久化（异步后台线程批量落盘，不阻塞玩家编辑热路径）。
    pub(super) fn persist_chunk_in(&self, dimension: &str, cx: i32, cz: i32) {
        if self.save_dir.is_none() {
            return;
        }
        let Some(dimension) = dimension::normalize(dimension) else {
            return;
        };
        let inserted = self
            .dirty_chunks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((dimension.to_string(), (cx, cz)));
        if inserted {
            DIRTY_CHUNK_COUNT.fetch_add(1, Ordering::Release);
        }
    }

    /// 将一个标脏区块同步写回该维度 `.mca`（仅在 `flush_dirty_chunks` 中调用）。
    pub(super) fn persist_chunk_now(&self, dimension: &str, cx: i32, cz: i32) -> bool {
        if self.save_dir.is_none() {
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
        let Some(save) = &self.save_dir else {
            return false;
        };
        let Some(dimension) = dimension::normalize(dimension) else {
            return false;
        };
        let region = qexed_world::region::region_path(
            &dimension::region_dir(save, &dimension),
            cx,
            cz,
        );
        let local_x = cx.rem_euclid(32);
        let local_z = cz.rem_euclid(32);
        qexed_world::region::write_chunk(&region, local_x, local_z, bytes).is_ok()
    }

    /// 刷出全部待持久化区块，返回实际写盘数量；`on_exit` 与后台线程均调用。
    pub fn flush_dirty_chunks(&self) -> usize {
        // 稳态 20-tick 分支下几乎无脏区块：原子计数为 0 时连空 set 锁都不必抢。
        if DIRTY_CHUNK_COUNT.load(Ordering::Acquire) == 0 {
            return 0;
        }
        let batch: Vec<(String, (i32, i32))> = {
            let mut dirty = self.dirty_chunks.lock().unwrap_or_else(|e| e.into_inner());
            dirty.drain().collect()
        };
        DIRTY_CHUNK_COUNT.fetch_sub(batch.len(), Ordering::Release);
        if batch.len() <= 1 || self.save_dir.is_none() {
            let mut written = 0;
            for (dimension, (cx, cz)) in batch {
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
            .filter_map(|(dimension, (cx, cz))| {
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
    pub fn dirty_chunk_count(&self) -> usize {
        self.dirty_chunks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .len()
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
            self.refresh_shape_neighbors(dimension, x, y, z);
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
                if chunk.set_block(lx, y, lz, state_id) {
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
        if prev.is_some() {
            self.persist_chunk_in(&dimension, cx, cz);
            if let Some(name) = self.registry.block_state_name(state_id) {
                let (base, props) = redstone::parse_state_name(name);
                if redstone::is_wire_or_source(base, &props) || redstone::is_powered_consumer(base) {
                    self.enqueue_redstone(&dimension, x, y, z);
                }
            }
            if fluid::fluid_at(
                self.registry
                    .block_state_name(state_id)
                    .unwrap_or("minecraft:air"),
            )
            .is_some()
            {
                self.enqueue_fluid(&dimension, x, y, z);
            } else if let Some(prev_name) = prev.and_then(|id| self.registry.block_state_name(id))
                && fluid::fluid_at(prev_name).is_some()
            {
                // 流体被移除：让相邻流动方块在下一 tick 重新评估是否消散。
                self.enqueue_fluid_neighbors(&dimension, x, y, z);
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


    /// 方块变更后刷新 6 邻域连接类方块（墙/栅栏/玻璃板/铁栏杆/红石粉），
    /// 并广播 `block_update` 帧，避免客户端仍显示旧的连接形状。
    fn refresh_shape_neighbors(&self, dimension: &str, x: i32, y: i32, z: i32) {
        let mut frames = ReplyFrames::new();
        for (dx, dy, dz) in redstone::NEIGHBORS {
            let (nx, ny, nz) = (x + dx, y + dy, z + dz);
            let Some(state) = self.get_block_in(dimension, nx, ny, nz) else {
                continue;
            };
            let Some(name) = self.registry.block_state_name(state) else {
                continue;
            };
            let Some(next) = self.recomputed_connection_state(dimension, nx, ny, nz, name) else {
                continue;
            };
            if next != state
                && self
                    .set_block_in_inner(dimension, nx, ny, nz, next, false)
                    .is_some()
            {
                frames.push((PACKET_BLOCK_UPDATE, block_update_payload((nx, ny, nz), next)));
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
    ) -> Option<u32> {
        let (base, props) = redstone::parse_state_name(name);
        let dirs = [
            ("north", 0, 0, -1),
            ("south", 0, 0, 1),
            ("east", 1, 0, 0),
            ("west", -1, 0, 0),
        ];
        let wall_self = is_wall(base);
        let fence_self = is_fence(base);
        let pane_self = is_bar_or_pane(base);
        // 26.4.1 红石粉连接属性由 wire_state_from_getter 按 getConnectingSide 精确重算，
        // 此处不可用 is_solid 近似覆盖，否则同层固体邻居会使 side↔up 无限震荡。
        if base == "minecraft:redstone_wire" {
            return None;
        }
        if !wall_self && !fence_self && !pane_self {
            return None;
        }
        let neighbor_state = |dim: &str, nx: i32, ny: i32, nz: i32| -> String {
            self.get_block_in(dim, nx, ny, nz)
                .and_then(|id| self.registry.block_state_name(id))
                .map(str::to_string)
                .unwrap_or_default()
        };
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
                if let Some(save) = &self.save_dir {
                    let region = qexed_world::region::region_path(
                        &dimension::region_dir(save, &dim),
                        cx,
                        cz,
                    );
                    if let Ok(Some(bytes)) =
                        qexed_world::region::read_chunk(&region, cx.rem_euclid(32), cz.rem_euclid(32))
                    {
                        return Some(bytes);
                    }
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
