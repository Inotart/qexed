//! 类型化服务注册表：插件提供/消费 `Arc<dyn Trait>` 服务。
//!
//! 热路径应在启用期通过 [`ServiceRegistry::require`] 取一次并长期持有 `Arc`，
//! 不在 tick 中按字符串或类型反复查表。
//!
//! 服务键为 `ServiceCell<T>` 的 [`TypeId`]；`T` 可以是具体类型，也可以是
//! 未定长 trait object（如 `dyn Probe`），因此：
//! `provide::<dyn Probe>(Arc::new(ProbeImpl))` 与 `require::<dyn Probe>()` 成对使用。

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::error::KernelError;

/// 服务槽：以 `Arc<T>` 为值；`T` 允许未定长（trait object）。
struct ServiceCell<T: ?Sized> {
    value: Arc<T>,
}

type AnyService = Box<dyn Any + Send + Sync>;

/// 类型化服务注册表（`Clone` 共享同一份内部表）。
#[derive(Clone, Default)]
pub struct ServiceRegistry {
    inner: Arc<RwLock<HashMap<TypeId, AnyService>>>,
}

impl ServiceRegistry {
    /// 创建空服务注册表。
    pub fn new() -> Self {
        Self::default()
    }

    /// 注册一个服务；同类型已存在时返回 [`KernelError::ServiceAlreadyProvided`]。
    pub fn provide<T: ?Sized + Send + Sync + 'static>(
        &self,
        service: Arc<T>,
    ) -> Result<(), KernelError> {
        let type_id = TypeId::of::<ServiceCell<T>>();
        let mut guard = self.write();
        if guard.contains_key(&type_id) {
            return Err(KernelError::ServiceAlreadyProvided(std::any::type_name::<T>()));
        }
        guard.insert(type_id, Box::new(ServiceCell { value: service }));
        Ok(())
    }

    /// 注册或替换服务，返回被替换的旧服务。
    pub fn provide_or_replace<T: ?Sized + Send + Sync + 'static>(
        &self,
        service: Arc<T>,
    ) -> Option<Arc<T>> {
        let mut guard = self.write();
        guard
            .insert(TypeId::of::<ServiceCell<T>>(), Box::new(ServiceCell { value: service }))
            .and_then(|old| old.downcast::<ServiceCell<T>>().ok())
            .map(|cell| cell.value)
    }

    /// 取用服务；未注册返回 `None`。
    pub fn get<T: ?Sized + Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        let guard = self.read();
        guard
            .get(&TypeId::of::<ServiceCell<T>>())
            .and_then(|service| service.downcast_ref::<ServiceCell<T>>())
            .map(|cell| cell.value.clone())
    }

    /// 取用服务；未注册返回 [`KernelError::ServiceNotFound`]。
    pub fn require<T: ?Sized + Send + Sync + 'static>(&self) -> Result<Arc<T>, KernelError> {
        self.get::<T>()
            .ok_or(KernelError::ServiceNotFound(std::any::type_name::<T>()))
    }

    /// 移除服务并返回旧值。
    pub fn remove<T: ?Sized + Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        let mut guard = self.write();
        guard
            .remove(&TypeId::of::<ServiceCell<T>>())
            .and_then(|old| old.downcast::<ServiceCell<T>>().ok())
            .map(|cell| cell.value)
    }

    /// 按 [`TypeId`] 移除服务（插件失败回滚使用）。
    ///
    /// `type_id` 为 [`TypeId::of::<T>()`] 或 [`TypeId::of::<Arc<T>>()`]？注意：
    /// 内部键为 `TypeId::of::<ServiceCell<T>>()`，调用方应使用
    /// [`ServiceRegistry::service_type_id`] 获取对应键。
    pub fn remove_by_type(&self, type_id: TypeId) -> bool {
        self.write().remove(&type_id).is_some()
    }

    /// 计算服务类型 `T` 对应的内部键（供回滚/诊断使用）。
    pub fn service_type_id<T: ?Sized + 'static>() -> TypeId {
        TypeId::of::<ServiceCell<T>>()
    }

    /// 是否已注册该类型服务。
    pub fn contains<T: ?Sized + Send + Sync + 'static>(&self) -> bool {
        self.read().contains_key(&TypeId::of::<ServiceCell<T>>())
    }

    /// 已注册服务数量。
    pub fn len(&self) -> usize {
        self.read().len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.read().is_empty()
    }

    /// 清空所有服务。
    pub fn clear(&self) {
        self.write().clear();
    }

    fn read(&self) -> RwLockReadGuard<'_, HashMap<TypeId, AnyService>> {
        self.inner.read().unwrap_or_else(|err| err.into_inner())
    }

    fn write(&self) -> RwLockWriteGuard<'_, HashMap<TypeId, AnyService>> {
        self.inner.write().unwrap_or_else(|err| err.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    trait Probe: Send + Sync {
        fn value(&self) -> u32;
    }
    struct ProbeImpl(u32);
    impl Probe for ProbeImpl {
        fn value(&self) -> u32 {
            self.0
        }
    }

    #[test]
    fn typed_service_roundtrip_and_duplicate_rejection() {
        let services = ServiceRegistry::new();
        assert!(services.is_empty());
        assert!(services.require::<dyn Probe>().is_err());
        services
            .provide::<dyn Probe>(Arc::new(ProbeImpl(7)) as Arc<dyn Probe>)
            .unwrap();
        assert_eq!(services.require::<dyn Probe>().unwrap().value(), 7);
        assert!(matches!(
            services.provide::<dyn Probe>(Arc::new(ProbeImpl(9)) as Arc<dyn Probe>),
            Err(KernelError::ServiceAlreadyProvided(_))
        ));
        // 回滚按 `service_type_id` 移除。
        let type_id = ServiceRegistry::service_type_id::<dyn Probe>();
        assert!(services.remove_by_type(type_id));
        assert!(services.is_empty());
    }

    #[test]
    fn concrete_service_replace_and_remove() {
        let services = ServiceRegistry::new();
        services.provide(Arc::new(41_u32)).unwrap();
        assert_eq!(*services.require::<u32>().unwrap(), 41);
        let old = services.provide_or_replace(Arc::new(42_u32)).unwrap();
        assert_eq!(*old, 41);
        assert_eq!(*services.require::<u32>().unwrap(), 42);
        assert_eq!(*services.remove::<u32>().unwrap(), 42);
        assert!(!services.contains::<u32>());
    }
}
