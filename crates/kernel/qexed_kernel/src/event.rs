//! 事件总线：冷/热分离。
//!
//! - **冷事件**（[`EventBus`]）：类型化、优先级、可取消；适用于登录、方块破坏、命令等低频事件。
//! - **热事件**（[`HotEventTable`]）：按 [`RawId`] 稠密索引的批量回调表，无字符串/哈希查表；
//!   一次调用处理整片实体/方块状态切片，不在热循环里做逐实例事件分发。

use std::any::{Any, TypeId};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::registry::RawId;

/// 冷事件优先级（按枚举顺序从低到高调用；Monitor 最后执行）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EventPriority {
    Lowest = 0,
    Low = 1,
    Normal = 2,
    High = 3,
    Highest = 4,
    Monitor = 5,
}

/// 冷事件契约：实现类型即事件类型；支持取消语义（取消后停止后续 handler）。
pub trait Event: Send + Sync + 'static {
    /// 事件是否已被取消。
    fn is_cancelled(&self) -> bool {
        false
    }

    /// 取消事件。
    fn cancel(&mut self) {}
}

/// 冷事件处理器类型。
pub type ColdHandler<E> = Arc<dyn Fn(&mut E) + Send + Sync>;

/// 订阅标识（用于 [`EventBus::unsubscribe`]）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SubscriptionId(u64);

impl SubscriptionId {
    /// 原始编号。
    pub const fn raw(self) -> u64 {
        self.0
    }
}

struct StoredHandler {
    handler: Box<dyn Any + Send + Sync>,
    /// `Some(id)` 表示仅响应定向发布给该插件的事件；`None` 表示全局事件。
    plugin_id: Option<String>,
}

struct EventBusInner {
    next_id: u64,
    handlers: HashMap<TypeId, BTreeMap<EventPriority, Vec<(SubscriptionId, StoredHandler)>>>,
    subscriptions: HashMap<SubscriptionId, (TypeId, EventPriority)>,
}

impl Default for EventBusInner {
    fn default() -> Self {
        Self {
            next_id: 1,
            handlers: HashMap::new(),
            subscriptions: HashMap::new(),
        }
    }
}

/// 类型化冷事件总线（`Clone` 共享同一份内部表）。
#[derive(Clone, Default)]
pub struct EventBus {
    inner: Arc<RwLock<EventBusInner>>,
}

impl EventBus {
    /// 创建空事件总线。
    pub fn new() -> Self {
        Self::default()
    }

    /// 订阅事件 `E`，返回可用于取消的 [`SubscriptionId`]。
    ///
    /// 调用顺序按 [`EventPriority`] 从低到高；同优先级按订阅顺序。
    pub fn subscribe<E, F>(&self, priority: EventPriority, handler: F) -> SubscriptionId
    where
        E: Event,
        F: Fn(&mut E) + Send + Sync + 'static,
    {
        self.subscribe_scoped(None, priority, handler)
    }

    /// 为指定插件订阅定向事件（如 [`crate::config_events::PluginConfigRead`]）。
    ///
    /// 仅 [`Self::publish_to_plugin`] 传入同一 `plugin_id` 时才会触发；普通
    /// [`Self::publish`] 与其他插件的定向事件均不会触达，保证配置隔离。
    pub fn subscribe_for_plugin<E, F>(
        &self,
        plugin_id: impl Into<String>,
        priority: EventPriority,
        handler: F,
    ) -> SubscriptionId
    where
        E: Event,
        F: Fn(&mut E) + Send + Sync + 'static,
    {
        self.subscribe_scoped(Some(plugin_id.into()), priority, handler)
    }

    fn subscribe_scoped<E, F>(
        &self,
        plugin_id: Option<String>,
        priority: EventPriority,
        handler: F,
    ) -> SubscriptionId
    where
        E: Event,
        F: Fn(&mut E) + Send + Sync + 'static,
    {
        let handler: ColdHandler<E> = Arc::new(handler);
        let mut guard = self.write();
        let id = SubscriptionId(guard.next_id);
        guard.next_id += 1;
        let type_id = TypeId::of::<E>();
        guard
            .handlers
            .entry(type_id)
            .or_default()
            .entry(priority)
            .or_default()
            .push((
                id,
                StoredHandler {
                    handler: Box::new(handler),
                    plugin_id,
                },
            ));
        guard.subscriptions.insert(id, (type_id, priority));
        id
    }

    /// 取消订阅；返回是否找到并移除。
    pub fn unsubscribe(&self, id: SubscriptionId) -> bool {
        let mut guard = self.write();
        let Some((type_id, priority)) = guard.subscriptions.remove(&id) else {
            return false;
        };
        let mut remove_type = false;
        if let Some(by_priority) = guard.handlers.get_mut(&type_id) {
            if let Some(list) = by_priority.get_mut(&priority) {
                list.retain(|(existing, _)| *existing != id);
                if list.is_empty() {
                    by_priority.remove(&priority);
                }
            }
            remove_type = by_priority.is_empty();
        }
        if remove_type {
            guard.handlers.remove(&type_id);
        }
        true
    }

    /// 发布冷事件，按优先级依次调用全局 handler；事件被取消后停止后续 handler。
    ///
    /// 返回实际调用的 handler 数量。无订阅者时走快路径直接返回 0。
    pub fn publish<E: Event>(&self, event: &mut E) -> usize {
        self.publish_filtered(event, None)
    }

    /// 定向发布冷事件给 `plugin_id`：仅触发 [`Self::subscribe_for_plugin`] 为该插件
    /// 注册的 handler；全局 handler 与其他插件的订阅者均不会收到。
    pub fn publish_to_plugin<E: Event>(&self, plugin_id: &str, event: &mut E) -> usize {
        self.publish_filtered(event, Some(plugin_id))
    }

    fn publish_filtered<E: Event>(&self, event: &mut E, plugin_id: Option<&str>) -> usize {
        if event.is_cancelled() {
            return 0;
        }
        let handlers: Vec<ColdHandler<E>> = {
            let guard = self.read();
            let Some(by_priority) = guard.handlers.get(&TypeId::of::<E>()) else {
                return 0;
            };
            let mut collected = Vec::new();
            for list in by_priority.values() {
                for (_, stored) in list {
                    if stored.plugin_id.as_deref() == plugin_id
                        && let Some(handler) = stored.handler.downcast_ref::<ColdHandler<E>>()
                    {
                        collected.push(handler.clone());
                    }
                }
            }
            collected
        };
        let mut invoked = 0;
        for handler in handlers {
            if event.is_cancelled() {
                break;
            }
            handler(event);
            invoked += 1;
        }
        invoked
    }

    /// 事件类型 `E` 的订阅数量。
    pub fn handler_count<E: Event>(&self) -> usize {
        self.read()
            .handlers
            .get(&TypeId::of::<E>())
            .map(|by_priority| by_priority.values().map(Vec::len).sum())
            .unwrap_or(0)
    }

    /// 指定插件对事件类型 `E` 的定向订阅数量。
    pub fn handler_count_for_plugin<E: Event>(&self, plugin_id: &str) -> usize {
        self.read()
            .handlers
            .get(&TypeId::of::<E>())
            .map(|by_priority| {
                by_priority
                    .values()
                    .map(|list| {
                        list.iter()
                            .filter(|(_, stored)| stored.plugin_id.as_deref() == Some(plugin_id))
                            .count()
                    })
                    .sum()
            })
            .unwrap_or(0)
    }

    /// 清空所有订阅。
    pub fn clear(&self) {
        let mut guard = self.write();
        guard.handlers.clear();
        guard.subscriptions.clear();
    }

    fn read(&self) -> RwLockReadGuard<'_, EventBusInner> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> RwLockWriteGuard<'_, EventBusInner> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }
}

/// 热事件批量回调：一次处理一整片状态切片。
pub type HotCallback<T> = Arc<dyn Fn(&mut [T]) + Send + Sync>;

/// 按 [`RawId`] 稠密索引的热事件批量表。
///
/// 回调表按 `RawId` 作为下标直接索引 `Vec<Vec<HotCallback<T>>>`，热路径不做字符串/哈希查表；
/// 每次分发把整个批次切片交给回调，避免逐实例虚调用。
pub struct HotEventTable<T> {
    callbacks: Vec<Vec<HotCallback<T>>>,
}

impl<T> Default for HotEventTable<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> HotEventTable<T> {
    /// 创建空表。
    pub fn new() -> Self {
        Self {
            callbacks: Vec::new(),
        }
    }

    /// 为指定 `RawId` 注册批量回调；同一 `RawId` 可注册多个回调（按注册顺序调用）。
    pub fn register(&mut self, id: RawId, callback: HotCallback<T>) {
        let index = id.index();
        if self.callbacks.len() <= index {
            self.callbacks.resize_with(index + 1, Vec::new);
        }
        self.callbacks[index].push(callback);
    }

    /// 对 `id` 的整批状态调用全部已注册回调，返回调用次数。
    ///
    /// 未注册或 `id` 越界时零开销直接返回 0。
    #[inline]
    pub fn dispatch(&self, id: RawId, batch: &mut [T]) -> usize {
        let Some(list) = self.callbacks.get(id.index()) else {
            return 0;
        };
        for callback in list {
            callback(batch);
        }
        list.len()
    }

    /// 指定 `RawId` 的回调数量。
    pub fn callback_count(&self, id: RawId) -> usize {
        self.callbacks.get(id.index()).map(Vec::len).unwrap_or(0)
    }

    /// 已分配槽位数量（含空槽）。
    pub fn slot_count(&self) -> usize {
        self.callbacks.len()
    }

    /// 清空全部回调。
    pub fn clear(&mut self) {
        self.callbacks.clear();
    }
}

/// 热事件订阅位图：以 [`RawId`] 为位的紧凑集合，用于解析期拍平/快速过滤。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SubscriptionMask {
    words: Vec<u64>,
}

impl SubscriptionMask {
    /// 创建空位图。
    pub fn new() -> Self {
        Self::default()
    }

    /// 置位。
    pub fn insert(&mut self, id: RawId) {
        let index = id.index();
        let word = index / 64;
        if self.words.len() <= word {
            self.words.resize(word + 1, 0);
        }
        self.words[word] |= 1_u64 << (index % 64);
    }

    /// 清除位。
    pub fn remove(&mut self, id: RawId) {
        let index = id.index();
        let word = index / 64;
        if let Some(slot) = self.words.get_mut(word) {
            *slot &= !(1_u64 << (index % 64));
        }
    }

    /// 是否置位。
    #[inline]
    pub fn contains(&self, id: RawId) -> bool {
        let index = id.index();
        self.words
            .get(index / 64)
            .is_some_and(|word| (*word & (1_u64 << (index % 64))) != 0)
    }

    /// 置位数量。
    pub fn len(&self) -> usize {
        self.words.iter().map(|word| word.count_ones() as usize).sum()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|word| *word == 0)
    }

    /// 清空。
    pub fn clear(&mut self) {
        self.words.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct ProbeEvent {
        value: i32,
        cancelled: bool,
    }
    impl Event for ProbeEvent {
        fn is_cancelled(&self) -> bool {
            self.cancelled
        }
        fn cancel(&mut self) {
            self.cancelled = true;
        }
    }

    #[test]
    fn cold_event_priority_and_cancellation() {
        let bus = EventBus::new();
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let low_order = order.clone();
        bus.subscribe::<ProbeEvent, _>(EventPriority::Low, move |event| {
            low_order.lock().unwrap().push("low");
            event.value += 1;
        });
        let high_order = order.clone();
        bus.subscribe::<ProbeEvent, _>(EventPriority::High, move |event| {
            high_order.lock().unwrap().push("high");
            event.value *= 2;
            event.cancel();
        });
        let monitor_order = order.clone();
        let monitor_id = bus.subscribe::<ProbeEvent, _>(EventPriority::Monitor, move |_| {
            monitor_order.lock().unwrap().push("monitor");
        });

        let mut event = ProbeEvent {
            value: 1,
            cancelled: false,
        };
        assert_eq!(bus.publish(&mut event), 2);
        assert_eq!(event.value, 4);
        assert!(event.cancelled);
        assert_eq!(*order.lock().unwrap(), vec!["low", "high"]);
        assert_eq!(bus.handler_count::<ProbeEvent>(), 3);
        assert!(bus.unsubscribe(monitor_id));
        assert_eq!(bus.handler_count::<ProbeEvent>(), 2);
    }

    #[test]
    fn hot_event_table_dispatches_whole_batch_by_raw_id() {
        let mut table: HotEventTable<u32> = HotEventTable::new();
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let calls_clone = calls.clone();
        table.register(
            RawId::new(3),
            Arc::new(move |batch: &mut [u32]| {
                calls_clone.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                for value in batch {
                    *value += 10;
                }
            }),
        );
        let mut batch = [1, 2, 3];
        assert_eq!(table.dispatch(RawId::new(0), &mut batch), 0);
        assert_eq!(table.dispatch(RawId::new(3), &mut batch), 1);
        assert_eq!(batch, [11, 12, 13]);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);

        let mut mask = SubscriptionMask::new();
        mask.insert(RawId::new(3));
        mask.insert(RawId::new(70));
        assert!(mask.contains(RawId::new(3)));
        assert!(mask.contains(RawId::new(70)));
        assert!(!mask.contains(RawId::new(4)));
        assert_eq!(mask.len(), 2);
        mask.remove(RawId::new(3));
        assert!(!mask.contains(RawId::new(3)));
    }
}
