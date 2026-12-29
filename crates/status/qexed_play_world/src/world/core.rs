//! PlayWorld 构造、后台工作线程与基础访问器（`PlayWorld` 分片实现，零行为变更）。

use super::*;

impl PlayWorld {
    pub fn new(core: CoreSdk) -> Arc<Self> {
        let raw = std::env::var("QEXED_PLAY_VIEW_RADIUS")
            .or_else(|_| std::env::var("QEXED_PLAY_SPAWN_RADIUS"))
            .ok()
            .and_then(|raw| raw.trim().parse::<i32>().ok())
            .unwrap_or(3);
        Self::with_save_dir(core, raw, env_save_dir())
    }

    /// 兼容旧构造名：设置以玩家为中心的方形区块视距半径（0..=3）。
    pub fn with_spawn_radius(core: CoreSdk, view_radius: i32) -> Arc<Self> {
        Self::with_view_radius(core, view_radius)
    }

    /// 纯内存模式（测试/默认）：不读写存档文件。
    pub fn with_view_radius(core: CoreSdk, view_radius: i32) -> Arc<Self> {
        Self::with_save_dir(core, view_radius, None)
    }

    /// 指定存档目录（`<save>/playerdata` 与 `<save>/region`）；`None` 为纯内存模式。
    pub fn with_save_dir(core: CoreSdk, view_radius: i32, save_dir: Option<PathBuf>) -> Arc<Self> {
        Self::with_menus(core, view_radius, save_dir, Menus::load())
    }

    /// 显式指定管理目录与初始白名单开关（测试/嵌入方；避免依赖环境变量）。
    pub fn with_admin(
        core: CoreSdk,
        view_radius: i32,
        save_dir: Option<PathBuf>,
        admin_dir: Option<PathBuf>,
        whitelist_enabled: bool,
    ) -> Arc<Self> {
        Self::with_menus_admin(
            core,
            view_radius,
            save_dir,
            Menus::load(),
            admin_dir,
            whitelist_enabled,
        )
    }

    pub(super) fn with_menus(
        core: CoreSdk,
        view_radius: i32,
        save_dir: Option<PathBuf>,
        menus: Menus,
    ) -> Arc<Self> {
        let admin_dir = admin_dir_from_env(save_dir.as_deref());
        let whitelist_enabled = initial_whitelist_enabled(admin_dir.as_deref());
        Self::with_menus_admin(
            core,
            view_radius,
            save_dir,
            menus,
            admin_dir,
            whitelist_enabled,
        )
    }

    pub(super) fn with_menus_admin(
        core: CoreSdk,
        view_radius: i32,
        save_dir: Option<PathBuf>,
        menus: Menus,
        admin_dir: Option<PathBuf>,
        whitelist_enabled: bool,
    ) -> Arc<Self> {
        let registry = Registry::get();
        let seed = std::env::var("QEXED_WORLD_SEED")
            .ok()
            .and_then(|raw| raw.trim().parse::<i64>().ok())
            .unwrap_or(0);
        let rules = ServerRules::load(
            admin_dir.as_deref(),
            initial_difficulty(admin_dir.as_deref()).as_deref(),
        );
        let border = WorldBorder::load(admin_dir.as_deref());
        let work = Arc::new(WorkQueueShared {
            inner: Mutex::new(WorkQueue::new()),
            cond: Condvar::new(),
        });
        let world = Arc::new(Self {
            core,
            registry,
            view_radius: view_radius.clamp(0, 3),
            save_dir,
            players: Mutex::new(HashMap::new()),
            chunks: (0..region::CHUNK_SHARDS)
            .map(|_| Mutex::new(HashMap::new()))
            .collect(),
            loading: Mutex::new(HashSet::new()),
            loading_cond: Condvar::new(),
            work: work.clone(),
            ready: Mutex::new(HashMap::new()),
            broadcasts: Mutex::new(HashMap::new()),
            world_time: AtomicI64::new(0),
            seed,
            menus,
            active_menu: Mutex::new(HashMap::new()),
            hidden_players: Mutex::new(HashSet::new()),
            entities: Mutex::new(HashMap::new()),
            player_entity_ids: Mutex::new(HashMap::new()),
        player_tick_slots: Mutex::new(HashMap::new()),
        natural_mobs: spawning::NaturalMobStore::new(),
        dropped_items: DropStore::new(),
        last_drop_tick: AtomicU64::new(u64::MAX),
        projectiles: ProjectileStore::new(),
        last_projectile_tick: AtomicU64::new(u64::MAX),
        xp_orbs: OrbStore::new(),
        last_orb_tick: AtomicU64::new(u64::MAX),
        tnt_fuses: Mutex::new(HashMap::new()),
        last_tnt_tick: AtomicU64::new(u64::MAX),
        last_prune_tick: AtomicU64::new(u64::MAX),
            next_player_entity_id: AtomicI32::new(1),
            edit_regions: Mutex::new(HashMap::new()),
            last_step: Mutex::new(HashMap::new()),
            on_ground: Mutex::new(HashMap::new()),
            crafting_grids: Mutex::new(HashMap::new()),
            active_furnace: Mutex::new(HashMap::new()),
            anvils: Mutex::new(HashMap::new()),
            enchanting_sessions: Mutex::new(HashMap::new()),
            grindstones: Mutex::new(HashMap::new()),
            smithing_sessions: Mutex::new(HashMap::new()),
            active_brewing: Mutex::new(HashMap::new()),
            active_ender_chest: Mutex::new(HashSet::new()),
            active_beacon: Mutex::new(HashMap::new()),
            active_container: Mutex::new(HashMap::new()),
            last_furnace_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            last_hopper_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            last_brewing_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            last_entity_tick: AtomicU64::new(u64::MAX),
            admin: Mutex::new(ServerAdmin::load(admin_dir.clone(), whitelist_enabled)),
            admin_dir,
            rules: Mutex::new(rules),
            border: Mutex::new(border),
            last_border_tick: AtomicU64::new(u64::MAX),
            weather: Mutex::new(WeatherState::default()),
            last_weather_tick: AtomicU64::new(u64::MAX),
            fires: Mutex::new(HashSet::new()),
            last_fire_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            region_locks: region::RegionLocks::default(),
            region_scheduler: region::RegionScheduler::default(),
            world_tick: AtomicU64::new(0),
            redstone_queue: Mutex::new(RedstoneQueue::default()),
            button_releases: Mutex::new(Vec::new()),
            repeater_schedule: Mutex::new(Vec::new()),
            last_random_tick: (0..TICK_BUCKETS)
                .map(|_| AtomicU64::new(u64::MAX))
                .collect(),
            fluid_queue: Mutex::new(HashSet::new()),
            last_fluid_tick: AtomicU64::new(u64::MAX),
            dirty_chunks: Mutex::new(HashSet::new()),
            player_effects: Mutex::new(HashMap::new()),
            gameplay_hooks: Mutex::new(GameplayHooks::default()),
        });
        // Folia 式多区域区块工作线程：共享单飞队列，不同区域并行生成/编码；
        // 线程均持 Weak，世界释放后自动退出。`QEXED_PLAY_CHUNK_WORKERS` 可显式控制并发。
        let workers = std::env::var("QEXED_PLAY_CHUNK_WORKERS")
            .ok()
            .and_then(|raw| raw.parse::<usize>().ok())
            .unwrap_or_else(|| {
                std::thread::available_parallelism()
                    .map(|n| n.get().clamp(1, 4))
                    .unwrap_or(2)
            })
            .clamp(1, 16);
        let weak = Arc::downgrade(&world);
        for index in 0..workers {
            let weak = weak.clone();
            let work = work.clone();
            std::thread::Builder::new()
                .name(format!("qexed-play-chunks-{index}"))
                .spawn(move || Self::background_worker(weak, work))
                .expect("spawn chunk worker");
        }
        world
    }

    pub(super) fn background_worker(weak: Weak<Self>, shared: Arc<WorkQueueShared>) {
        loop {
            let ((dimension, coord), waiters) = {
                let mut queue = shared.inner.lock().unwrap_or_else(|e| e.into_inner());
                loop {
                    if let Some(key) = queue.queue.pop_front() {
                        if let Some(waiters) = queue.queued.remove(&key) {
                            queue.inflight.insert(key.clone(), waiters.clone());
                            break (key, waiters);
                        }
                        continue;
                    }
                    queue = shared
                        .cond
                        .wait(queue)
                        .unwrap_or_else(|e| e.into_inner());
                }
            };
            // 等待期间只持 `shared`，不持 `PlayWorld` 强引用；取到票据后才升级。
            let Some(world) = weak.upgrade() else {
                return;
            };
            let built = world.build_chunk_payload(&dimension, coord, &waiters);
            let mut notify = false;
            {
                let mut queue = world.work.inner.lock().unwrap_or_else(|e| e.into_inner());
                let key = (dimension.clone(), coord);
                let final_waiters = queue.inflight.remove(&key).unwrap_or_default();
                match built {
                    Some(payload) => {
                        // 在释放 work 锁前把 ready 入队，避免 drain 观察到
                        // pending==0 而 ready 尚未写入的竞态。
                        let online: Vec<Uuid> = {
                            let players =
                                world.players.lock().unwrap_or_else(|e| e.into_inner());
                            final_waiters
                                .into_iter()
                                .filter(|uuid| players.contains_key(uuid))
                                .collect()
                        };
                        if !online.is_empty() {
                            let mut payload = Some(payload);
                            let mut ready =
                                world.ready.lock().unwrap_or_else(|e| e.into_inner());
                            let last = online.len() - 1;
                            for (index, uuid) in online.into_iter().enumerate() {
                                let data = if index == last {
                                    payload.take().unwrap_or_default()
                                } else {
                                    payload.as_ref().cloned().unwrap_or_default()
                                };
                                ready
                                    .entry(uuid)
                                    .or_default()
                                    .push((dimension.clone(), coord, data));
                            }
                        }
                    }
                    None => {
                        // 生成期间新加入的等待者需要重新排队（避免检查与并入之间丢失唤醒）。
                        let fresh: HashSet<Uuid> = final_waiters
                            .iter()
                            .filter(|uuid| !waiters.contains(*uuid))
                            .copied()
                            .collect();
                        if !fresh.is_empty() {
                            queue.queued.insert(key.clone(), fresh);
                            queue.queue.push_back(key);
                            notify = true;
                        }
                    }
                }
            }
            if notify {
                shared.cond.notify_all();
            }
        }
    }

    /// 后台生成单个区块并编码为 779 帧；若所有等待者都已走远/离开/切换维度则跳过。
    pub(super) fn build_chunk_payload(
        &self,
        dimension: &str,
        coord: (i32, i32),
        waiters: &HashSet<Uuid>,
    ) -> Option<Vec<u8>> {
        let needed = {
            let players = self.players.lock().unwrap_or_else(|e| e.into_inner());
            waiters.iter().any(|uuid| {
                players.get(uuid).is_some_and(|session| {
                    session.dimension == dimension
                        && !session.sent.contains(&coord)
                        && (session.center.0 - coord.0).abs() <= self.view_radius
                        && (session.center.1 - coord.1).abs() <= self.view_radius
                })
            })
        };
        if !needed {
            return None;
        }
        self.chunk_in(dimension, coord.0, coord.1).ok()?;
        let chunk = self.chunk_arc(dimension, coord.0, coord.1)?;
        Some(chunk.level_chunk_with_light_payload())
    }

    pub fn registry(&self) -> &'static Registry {
        self.registry
    }

    pub fn view_radius(&self) -> i32 {
        self.view_radius
    }

    pub fn save_dir(&self) -> Option<&Path> {
        self.save_dir.as_deref()
    }

    /// 管理数据快照（只读副本）。
    pub fn admin_snapshot(&self) -> ServerAdmin {
        self.admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 游戏规则快照（只读副本）。
    pub fn rules_snapshot(&self) -> ServerRules {
        self.rules
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 世界边界快照。
    pub fn world_border_snapshot(&self) -> WorldBorder {
        self.border
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 推进世界边界尺寸插值（同一 tick 只推进一次）。
    pub fn tick_world_border_for(&self, tick: u64) -> ReplyFrames {
        if self.last_border_tick.swap(tick, Ordering::Relaxed) == tick {
            return Vec::new();
        }
        let mut border = self.border.lock().unwrap_or_else(|e| e.into_inner());
        border.tick();
        Vec::new()
    }

}
