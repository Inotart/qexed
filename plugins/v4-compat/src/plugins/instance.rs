use std::{
    collections::{BTreeSet, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use anyhow::{Context, Result};
use wasmtime::{Engine, Instance, Linker, Memory, Module, Store, TypedFunc};

use super::{
    PluginEvent, PluginState,
    host::{
        PluginHostServices, host_config_exists, host_config_read, host_config_write,
        host_economy_async_forget, host_economy_async_poll, host_economy_balance,
        host_economy_balance_async, host_economy_currency_info, host_economy_deposit,
        host_economy_deposit_async, host_economy_register_currency, host_economy_set_balance,
        host_economy_set_balance_async, host_economy_storage, host_economy_withdraw,
        host_economy_withdraw_async, host_entity_move, host_entity_remove, host_entity_upsert,
        host_geyser_player_info, host_http_request, host_localize, host_log, host_lottery_roll,
        host_pathfinding_find, host_plugin_call, host_plugin_service_exists, host_random_pool_roll,
        host_storage_delete, host_storage_exists, host_storage_get, host_storage_set,
        host_structured_storage_async_forget, host_structured_storage_async_poll,
        host_structured_storage_delete, host_structured_storage_delete_async,
        host_structured_storage_exists, host_structured_storage_exists_async,
        host_structured_storage_get, host_structured_storage_get_async,
        host_structured_storage_set, host_structured_storage_set_async, host_time_millis,
        host_world_break_block, host_world_register_edit_region, host_world_set_block,
        host_world_set_blocks,
    },
    sandbox::SandboxConfig,
};
use qexed_plugin_api::PluginManifest;

const MAX_EVENT_PAYLOAD_BYTES: usize = 1024 * 1024;
const MAX_QUERY_RESPONSE_BYTES: usize = 1024 * 1024;

pub(super) struct PluginInstance {
    pub(super) path: PathBuf,
    pub(super) name: String,
    pub(super) manifest: PluginManifest,
    pub(super) priority: i32,
    supported_events: HashSet<PluginEvent>,
    store: Store<PluginState>,
    instance: Instance,
    memory: Memory,
    alloc: TypedFunc<i32, i32>,
    dealloc: Option<TypedFunc<(i32, i32), ()>>,
    fuel_per_call: u64,
    epoch_deadline_ticks: u64,
}

fn register_host_apis(linker: &mut Linker<PluginState>) -> Result<()> {
    linker
        .func_wrap("qexed", "config_exists", host_config_exists)
        .map_err(|err| anyhow::anyhow!("register plugin config_exists API: {err}"))?;
    linker
        .func_wrap("qexed", "config_read", host_config_read)
        .map_err(|err| anyhow::anyhow!("register plugin config_read API: {err}"))?;
    linker
        .func_wrap("qexed", "config_write", host_config_write)
        .map_err(|err| anyhow::anyhow!("register plugin config_write API: {err}"))?;
    linker
        .func_wrap("qexed", "storage_exists", host_storage_exists)
        .map_err(|err| anyhow::anyhow!("register plugin storage_exists API: {err}"))?;
    linker
        .func_wrap("qexed", "storage_get", host_storage_get)
        .map_err(|err| anyhow::anyhow!("register plugin storage_get API: {err}"))?;
    linker
        .func_wrap("qexed", "storage_set", host_storage_set)
        .map_err(|err| anyhow::anyhow!("register plugin storage_set API: {err}"))?;
    linker
        .func_wrap("qexed", "storage_delete", host_storage_delete)
        .map_err(|err| anyhow::anyhow!("register plugin storage_delete API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_exists",
            host_structured_storage_exists,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_exists API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_get",
            host_structured_storage_get,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_get API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_set",
            host_structured_storage_set,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_set API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_delete",
            host_structured_storage_delete,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_delete API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_exists_async",
            host_structured_storage_exists_async,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_exists_async API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_get_async",
            host_structured_storage_get_async,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_get_async API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_set_async",
            host_structured_storage_set_async,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_set_async API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_delete_async",
            host_structured_storage_delete_async,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_delete_async API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_async_poll",
            host_structured_storage_async_poll,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_async_poll API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "structured_storage_async_forget",
            host_structured_storage_async_forget,
        )
        .map_err(|err| anyhow::anyhow!("register plugin structured_storage_async_forget API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "economy_register_currency",
            host_economy_register_currency,
        )
        .map_err(|err| anyhow::anyhow!("register plugin economy_register_currency API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_currency_info", host_economy_currency_info)
        .map_err(|err| anyhow::anyhow!("register plugin economy_currency_info API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_storage", host_economy_storage)
        .map_err(|err| anyhow::anyhow!("register plugin economy_storage API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_balance", host_economy_balance)
        .map_err(|err| anyhow::anyhow!("register plugin economy_balance API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_set_balance", host_economy_set_balance)
        .map_err(|err| anyhow::anyhow!("register plugin economy_set_balance API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_deposit", host_economy_deposit)
        .map_err(|err| anyhow::anyhow!("register plugin economy_deposit API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_withdraw", host_economy_withdraw)
        .map_err(|err| anyhow::anyhow!("register plugin economy_withdraw API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_balance_async", host_economy_balance_async)
        .map_err(|err| anyhow::anyhow!("register plugin economy_balance_async API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "economy_set_balance_async",
            host_economy_set_balance_async,
        )
        .map_err(|err| anyhow::anyhow!("register plugin economy_set_balance_async API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_deposit_async", host_economy_deposit_async)
        .map_err(|err| anyhow::anyhow!("register plugin economy_deposit_async API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "economy_withdraw_async",
            host_economy_withdraw_async,
        )
        .map_err(|err| anyhow::anyhow!("register plugin economy_withdraw_async API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_async_poll", host_economy_async_poll)
        .map_err(|err| anyhow::anyhow!("register plugin economy_async_poll API: {err}"))?;
    linker
        .func_wrap("qexed", "economy_async_forget", host_economy_async_forget)
        .map_err(|err| anyhow::anyhow!("register plugin economy_async_forget API: {err}"))?;
    linker
        .func_wrap("qexed", "lottery_roll", host_lottery_roll)
        .map_err(|err| anyhow::anyhow!("register plugin lottery_roll API: {err}"))?;
    linker
        .func_wrap("qexed", "pathfinding_find", host_pathfinding_find)
        .map_err(|err| anyhow::anyhow!("register plugin pathfinding_find API: {err}"))?;
    linker
        .func_wrap("qexed", "geyser_player_info", host_geyser_player_info)
        .map_err(|err| anyhow::anyhow!("register plugin geyser_player_info API: {err}"))?;
    linker
        .func_wrap("qexed", "world_set_block", host_world_set_block)
        .map_err(|err| anyhow::anyhow!("register plugin world_set_block API: {err}"))?;
    linker
        .func_wrap("qexed", "world_set_blocks", host_world_set_blocks)
        .map_err(|err| anyhow::anyhow!("register plugin world_set_blocks API: {err}"))?;
    linker
        .func_wrap("qexed", "world_break_block", host_world_break_block)
        .map_err(|err| anyhow::anyhow!("register plugin world_break_block API: {err}"))?;
    linker
        .func_wrap(
            "qexed",
            "world_register_edit_region",
            host_world_register_edit_region,
        )
        .map_err(|err| anyhow::anyhow!("register plugin world_register_edit_region API: {err}"))?;
    linker
        .func_wrap("qexed", "random_pool_roll", host_random_pool_roll)
        .map_err(|err| anyhow::anyhow!("register plugin random_pool_roll API: {err}"))?;
    linker
        .func_wrap("qexed", "entity_upsert", host_entity_upsert)
        .map_err(|err| anyhow::anyhow!("register plugin entity_upsert API: {err}"))?;
    linker
        .func_wrap("qexed", "entity_move", host_entity_move)
        .map_err(|err| anyhow::anyhow!("register plugin entity_move API: {err}"))?;
    linker
        .func_wrap("qexed", "entity_remove", host_entity_remove)
        .map_err(|err| anyhow::anyhow!("register plugin entity_remove API: {err}"))?;
    linker
        .func_wrap("qexed", "time_millis", host_time_millis)
        .map_err(|err| anyhow::anyhow!("register plugin time_millis API: {err}"))?;
    linker
        .func_wrap("qexed", "plugin_service_exists", host_plugin_service_exists)
        .map_err(|err| anyhow::anyhow!("register plugin_service_exists API: {err}"))?;
    linker
        .func_wrap("qexed", "plugin_call", host_plugin_call)
        .map_err(|err| anyhow::anyhow!("register plugin_call API: {err}"))?;
    linker
        .func_wrap("qexed", "http_request", host_http_request)
        .map_err(|err| anyhow::anyhow!("register http_request API: {err}"))?;
    linker
        .func_wrap("qexed", "localize", host_localize)
        .map_err(|err| anyhow::anyhow!("register plugin localize API: {err}"))?;
    Ok(())
}

impl PluginInstance {
    pub(super) fn load(
        engine: &Engine,
        path: PathBuf,
        services: Arc<PluginHostServices>,
        sandbox: &SandboxConfig,
    ) -> Result<Self> {
        let module = Module::from_file(engine, &path)
            .map_err(|err| anyhow::anyhow!("编译插件 {}: {err}", path.display()))?;
        Self::build(path, module, services, sandbox)
    }

    #[cfg(test)]
    pub(super) fn from_wasm_bytes(
        name: &str,
        bytes: &[u8],
        services: Arc<PluginHostServices>,
        sandbox: &SandboxConfig,
    ) -> Result<Self> {
        let engine = sandbox.engine()?;
        let module = Module::new(&engine, bytes)
            .map_err(|err| anyhow::anyhow!("编译 WASM 插件 {name}: {err}"))?;
        Self::build(PathBuf::from(format!("{name}.wasm")), module, services, sandbox)
    }

    fn build(
        path: PathBuf,
        module: Module,
        services: Arc<PluginHostServices>,
        sandbox: &SandboxConfig,
    ) -> Result<Self> {
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("plugin")
            .to_string();
        let missing = sandbox.capabilities.missing_for_module(&module);
        if !missing.is_empty() {
            let names = missing
                .iter()
                .map(|capability| capability.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            anyhow::bail!("插件 {name} 请求未授权能力: {names}");
        }
        let exported_names = module
            .exports()
            .map(|export| export.name().to_string())
            .collect::<HashSet<_>>();
        let supported_events = PluginEvent::ALL
            .iter()
            .copied()
            .filter(|event| exported_names.contains(event.export_name()))
            .collect::<HashSet<_>>();
        let counters = services.counters().clone();
        let mut store = Store::new(
            module.engine(),
            PluginState {
                name: name.clone(),
                services,
                capabilities: sandbox.capabilities.clone(),
                denied_warnings: Mutex::new(BTreeSet::new()),
                counters,
            },
        );
        store
            .set_fuel(sandbox.fuel_per_call)
            .map_err(|err| anyhow::anyhow!("设置插件 {name} fuel 失败: {err}"))?;
        store.set_epoch_deadline(sandbox.epoch_deadline_ticks);
        store.epoch_deadline_trap();
        let mut linker = Linker::new(module.engine());
        linker
            .func_wrap("qexed", "log", host_log)
            .map_err(|err| anyhow::anyhow!("注册插件宿主日志 API: {err}"))?;
        register_host_apis(&mut linker)?;
        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(|err| anyhow::anyhow!("实例化插件 {}: {err}", path.display()))?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .with_context(|| format!("插件 {name} 缺少导出 memory"))?;
        let alloc = instance
            .get_typed_func::<i32, i32>(&mut store, "qexed_plugin_alloc")
            .map_err(|err| anyhow::anyhow!("插件 {name} 缺少导出 qexed_plugin_alloc: {err}"))?;
        let dealloc = instance
            .get_typed_func::<(i32, i32), ()>(&mut store, "qexed_plugin_dealloc")
            .ok();
        store
            .set_fuel(sandbox.fuel_per_call)
            .map_err(|err| anyhow::anyhow!("重置插件 {name} fuel 失败: {err}"))?;
        store.set_epoch_deadline(sandbox.epoch_deadline_ticks);
        let priority = instance
            .get_typed_func::<(), i32>(&mut store, "qexed_plugin_priority")
            .ok()
            .map(|priority| priority.call(&mut store, ()))
            .transpose()
            .map_err(|err| anyhow::anyhow!("读取插件 {name} 优先级失败: {err}"))?
            .unwrap_or(0);
        let manifest = read_manifest(
            &instance,
            &mut store,
            &memory,
            &alloc,
            dealloc.as_ref(),
            &name,
        )
        .unwrap_or_else(|err| {
            log::warn!("WASM plugin manifest read failed: plugin={name}, error={err:#}");
            default_manifest(&name)
        });

        Ok(Self {
            path,
            name,
            manifest,
            priority,
            supported_events,
            store,
            instance,
            memory,
            alloc,
            dealloc,
            fuel_per_call: sandbox.fuel_per_call,
            epoch_deadline_ticks: sandbox.epoch_deadline_ticks,
        })
    }

    /// 每次插件调用前补充 fuel 与 epoch 预算，避免多次事件共享同一配额。
    fn reset_budget(&mut self) -> Result<()> {
        self.store
            .set_fuel(self.fuel_per_call)
            .map_err(|err| anyhow::anyhow!("重置 WASM fuel 失败: {err}"))?;
        self.store.set_epoch_deadline(self.epoch_deadline_ticks);
        self.store.epoch_deadline_trap();
        Ok(())
    }

    pub(super) fn supported_events(&self) -> &HashSet<PluginEvent> {
        &self.supported_events
    }

    pub(super) fn call_event(&mut self, event: PluginEvent, payload: &[u8]) -> Result<()> {
        if payload.len() > MAX_EVENT_PAYLOAD_BYTES {
            anyhow::bail!(
                "插件事件 payload 超过限制: {} > {}",
                payload.len(),
                MAX_EVENT_PAYLOAD_BYTES
            );
        }
        self.reset_budget()?;

        match event {
            PluginEvent::Init => {
                let Some(func) = self
                    .instance
                    .get_typed_func::<(), ()>(&mut self.store, event.export_name())
                    .ok()
                else {
                    return Ok(());
                };
                func.call(&mut self.store, ())?;
            }
            _ => {
                let Some(func) = self
                    .instance
                    .get_typed_func::<(i32, i32), ()>(&mut self.store, event.export_name())
                    .ok()
                else {
                    return Ok(());
                };

                let len = i32::try_from(payload.len()).context("插件事件 payload 长度溢出")?;
                let ptr = self.alloc.call(&mut self.store, len)?;
                let offset = usize::try_from(ptr).context("插件分配器返回负地址")?;
                self.memory.write(&mut self.store, offset, payload)?;
                func.call(&mut self.store, (ptr, len))?;

                if let Some(dealloc) = &self.dealloc {
                    dealloc.call(&mut self.store, (ptr, len))?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn call_query(
        &mut self,
        event: PluginEvent,
        payload: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        if payload.len() > MAX_EVENT_PAYLOAD_BYTES {
            anyhow::bail!(
                "鎻掍欢鏌ヨ payload 瓒呰繃闄愬埗: {} > {}",
                payload.len(),
                MAX_EVENT_PAYLOAD_BYTES
            );
        }
        self.reset_budget()?;

        let Some(func) = self
            .instance
            .get_typed_func::<(i32, i32), i64>(&mut self.store, event.export_name())
            .ok()
        else {
            return Ok(None);
        };

        let len = i32::try_from(payload.len()).context("鎻掍欢鏌ヨ payload 闀垮害婧㈠嚭")?;
        let ptr = self.alloc.call(&mut self.store, len)?;
        let offset = usize::try_from(ptr).context("鎻掍欢鍒嗛厤鍣ㄨ繑鍥炶礋鍦板潃")?;
        self.memory.write(&mut self.store, offset, payload)?;
        let response = func.call(&mut self.store, (ptr, len))?;
        if let Some(dealloc) = &self.dealloc {
            dealloc.call(&mut self.store, (ptr, len))?;
        }

        let response_ptr = (response >> 32) as i32;
        let response_len = response as i32;
        if response_ptr <= 0 || response_len <= 0 {
            return Ok(None);
        }
        let response_len_usize =
            usize::try_from(response_len).context("鎻掍欢鏌ヨ杩斿洖浜嗚礋闀垮害")?;
        if response_len_usize > MAX_QUERY_RESPONSE_BYTES {
            anyhow::bail!(
                "鎻掍欢鏌ヨ response 瓒呰繃闄愬埗: {} > {}",
                response_len_usize,
                MAX_QUERY_RESPONSE_BYTES
            );
        }
        let response_offset =
            usize::try_from(response_ptr).context("鎻掍欢鏌ヨ杩斿洖浜嗚礋鍦板潃")?;
        let mut bytes = vec![0; response_len_usize];
        self.memory
            .read(&mut self.store, response_offset, &mut bytes)
            .context("璇诲彇鎻掍欢鏌ヨ response")?;
        if let Some(dealloc) = &self.dealloc {
            dealloc.call(&mut self.store, (response_ptr, response_len))?;
        }
        Ok(Some(bytes))
    }

    pub(super) fn call_event_or_query(
        &mut self,
        event: PluginEvent,
        payload: &[u8],
    ) -> Result<Option<Vec<u8>>> {
        if payload.len() > MAX_EVENT_PAYLOAD_BYTES {
            anyhow::bail!(
                "鎻掍欢浜嬩欢 payload 瓒呰繃闄愬埗: {} > {}",
                payload.len(),
                MAX_EVENT_PAYLOAD_BYTES
            );
        }
        self.reset_budget()?;

        if let Ok(func) = self
            .instance
            .get_typed_func::<(i32, i32), i64>(&mut self.store, event.export_name())
        {
            let len = i32::try_from(payload.len()).context("鎻掍欢 query payload 闀垮害婧㈠嚭")?;
            let ptr = self.alloc.call(&mut self.store, len)?;
            let offset = usize::try_from(ptr).context("鎻掍欢鍒嗛厤鍣ㄨ繑鍥炶礋鍦板潃")?;
            self.memory.write(&mut self.store, offset, payload)?;
            let response = func.call(&mut self.store, (ptr, len))?;
            if let Some(dealloc) = &self.dealloc {
                dealloc.call(&mut self.store, (ptr, len))?;
            }

            let response_ptr = (response >> 32) as i32;
            let response_len = response as i32;
            if response_ptr <= 0 || response_len <= 0 {
                return Ok(None);
            }
            let response_len_usize =
                usize::try_from(response_len).context("鎻掍欢 query response 闀垮害鏃犳晥")?;
            if response_len_usize > MAX_QUERY_RESPONSE_BYTES {
                anyhow::bail!(
                    "鎻掍欢 query response 瓒呰繃闄愬埗: {} > {}",
                    response_len_usize,
                    MAX_QUERY_RESPONSE_BYTES
                );
            }
            let response_offset =
                usize::try_from(response_ptr).context("鎻掍欢 query response 鍦板潃鏃犳晥")?;
            let mut bytes = vec![0; response_len_usize];
            self.memory
                .read(&mut self.store, response_offset, &mut bytes)
                .context("璇诲彇鎻掍欢 query response 澶辫触")?;
            if let Some(dealloc) = &self.dealloc {
                dealloc.call(&mut self.store, (response_ptr, response_len))?;
            }
            return Ok(Some(bytes));
        }

        if let Ok(func) = self
            .instance
            .get_typed_func::<(i32, i32), ()>(&mut self.store, event.export_name())
        {
            let len = i32::try_from(payload.len()).context("鎻掍欢浜嬩欢 payload 闀垮害婧㈠嚭")?;
            let ptr = self.alloc.call(&mut self.store, len)?;
            let offset = usize::try_from(ptr).context("鎻掍欢鍒嗛厤鍣ㄨ繑鍥炶礋鍦板潃")?;
            self.memory.write(&mut self.store, offset, payload)?;
            func.call(&mut self.store, (ptr, len))?;
            if let Some(dealloc) = &self.dealloc {
                dealloc.call(&mut self.store, (ptr, len))?;
            }
        }

        Ok(None)
    }
}

fn read_manifest(
    instance: &Instance,
    store: &mut Store<PluginState>,
    memory: &Memory,
    alloc: &TypedFunc<i32, i32>,
    dealloc: Option<&TypedFunc<(i32, i32), ()>>,
    name: &str,
) -> Result<PluginManifest> {
    let Ok(func) = instance.get_typed_func::<(i32, i32), i64>(&mut *store, "qexed_plugin_manifest")
    else {
        return Ok(default_manifest(name));
    };

    let ptr = alloc.call(&mut *store, 0)?;
    let response = func.call(&mut *store, (ptr, 0))?;
    if let Some(dealloc) = dealloc {
        dealloc.call(&mut *store, (ptr, 0))?;
    }
    let response_ptr = (response >> 32) as i32;
    let response_len = response as i32;
    if response_ptr <= 0 || response_len <= 0 {
        return Ok(default_manifest(name));
    }

    let response_len = usize::try_from(response_len).context("plugin manifest length")?;
    if response_len > MAX_QUERY_RESPONSE_BYTES {
        anyhow::bail!("plugin manifest response too large: {response_len}");
    }
    let response_offset = usize::try_from(response_ptr).context("plugin manifest pointer")?;
    let mut bytes = vec![0; response_len];
    memory.read(&mut *store, response_offset, &mut bytes)?;
    if let Some(dealloc) = dealloc {
        dealloc.call(&mut *store, (response_ptr, response_len as i32))?;
    }

    let mut manifest: PluginManifest = postcard::from_bytes(&bytes)?;
    if manifest.id.trim().is_empty() {
        manifest.id = name.to_string();
    }
    Ok(manifest)
}

fn default_manifest(name: &str) -> PluginManifest {
    PluginManifest {
        id: name.to_string(),
        version: String::new(),
        depends: Vec::new(),
        optional_depends: Vec::new(),
        load_after: Vec::new(),
        services: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use crate::plugins::sandbox::{Capabilities, Capability, DEFAULT_EPOCH_TICK_MS, DEFAULT_FUEL_PER_CALL};

    use super::*;

    fn uleb(mut value: usize, out: &mut Vec<u8>) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            out.push(byte);
            if value == 0 {
                break;
            }
        }
    }

    fn section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
        out.push(id);
        uleb(payload.len(), out);
        out.extend_from_slice(payload);
    }

    fn encode_name(name: &str, out: &mut Vec<u8>) {
        uleb(name.len(), out);
        out.extend_from_slice(name.as_bytes());
    }

    fn body(code: &[u8]) -> Vec<u8> {
        let mut inner = vec![0x00];
        inner.extend_from_slice(code);
        inner.push(0x0b);
        let mut out = Vec::new();
        uleb(inner.len(), &mut out);
        out.extend_from_slice(&inner);
        out
    }

    fn encode_exports(exports: &[(&str, u8, usize)], out: &mut Vec<u8>) {
        uleb(exports.len(), out);
        for (name, kind, index) in exports {
            encode_name(name, out);
            out.push(*kind);
            uleb(*index, out);
        }
    }

    /// 导出 memory / qexed_plugin_alloc / qexed_plugin_init（死循环）的最小 WASM。
    fn loop_wasm() -> Vec<u8> {
        let mut wasm = b"\x00asm\x01\x00\x00\x00".to_vec();
        let mut types = vec![0x02, 0x60, 0x00, 0x00, 0x60, 0x01, 0x7f, 0x01, 0x7f];
        section(1, &types, &mut wasm);
        types.clear();
        types.extend_from_slice(&[0x02, 0x00, 0x01]);
        section(3, &types, &mut wasm);
        section(5, &[0x01, 0x00, 0x01], &mut wasm);
        let mut exports = Vec::new();
        encode_exports(
            &[
                ("memory", 2, 0),
                ("qexed_plugin_alloc", 0, 1),
                ("qexed_plugin_init", 0, 0),
            ],
            &mut exports,
        );
        section(7, &exports, &mut wasm);
        let mut code = vec![0x02];
        code.extend_from_slice(&body(&[0x03, 0x40, 0x0c, 0x00, 0x0b]));
        code.extend_from_slice(&body(&[0x20, 0x00]));
        section(10, &code, &mut wasm);
        wasm
    }

    /// 导入一个 `qexed.<func>`（4 个 i32 参数、i64 返回），并导出 memory/alloc/init。
    fn import_host_wasm(func: &str, call_in_init: bool) -> Vec<u8> {
        let mut wasm = b"\x00asm\x01\x00\x00\x00".to_vec();
        let types = [
            0x03, 0x60, 0x04, 0x7f, 0x7f, 0x7f, 0x7f, 0x01, 0x7e, 0x60, 0x00, 0x00, 0x60, 0x01,
            0x7f, 0x01, 0x7f,
        ];
        section(1, &types, &mut wasm);
        let mut imports = vec![0x01];
        encode_name("qexed", &mut imports);
        encode_name(func, &mut imports);
        imports.extend_from_slice(&[0x00, 0x00]); // func, type 0
        section(2, &imports, &mut wasm);
        section(3, &[0x02, 0x01, 0x02], &mut wasm);
        section(5, &[0x01, 0x00, 0x01], &mut wasm);
        let mut exports = Vec::new();
        encode_exports(
            &[
                ("memory", 2, 0),
                ("qexed_plugin_alloc", 0, 2),
                ("qexed_plugin_init", 0, 1),
            ],
            &mut exports,
        );
        section(7, &exports, &mut wasm);
        let init_code: &[u8] = if call_in_init {
            &[
                0x41, 0x00, 0x41, 0x00, 0x41, 0x00, 0x41, 0x00, 0x10, 0x00, 0x1a,
            ]
        } else {
            &[]
        };
        let mut code = vec![0x02];
        code.extend_from_slice(&body(init_code));
        code.extend_from_slice(&body(&[0x20, 0x00]));
        section(10, &code, &mut wasm);
        wasm
    }

    fn test_sandbox() -> SandboxConfig {
        SandboxConfig {
            capabilities: Arc::new(Capabilities::compat_default()),
            fuel_per_call: DEFAULT_FUEL_PER_CALL,
            epoch_tick_ms: DEFAULT_EPOCH_TICK_MS,
            epoch_deadline_ticks: 8,
            epoch_enabled: false,
        }
    }

    #[test]
    fn fuel_trap_interrupts_infinite_loop_without_poisoning_store() {
        let sandbox = SandboxConfig {
            fuel_per_call: 10_000,
            epoch_enabled: false,
            ..test_sandbox()
        };
        let services = Arc::new(PluginHostServices::default());
        let mut plugin = PluginInstance::from_wasm_bytes(
            "spin",
            &loop_wasm(),
            services.clone(),
            &sandbox,
        )
        .expect("spin plugin should load");
        let first = plugin.call_event(PluginEvent::Init, &[]);
        assert!(first.is_err(), "infinite loop must be stopped by fuel");
        assert!(
            format!("{:#}", first.unwrap_err())
                .to_ascii_lowercase()
                .contains("fuel"),
            "expected fuel trap"
        );
        // 再次调用仍返回错误（而非崩溃或污染进程）。
        assert!(plugin.call_event(PluginEvent::Init, &[]).is_err());
        assert_eq!(services.counters().plugin_errors.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn epoch_deadline_interrupts_infinite_loop() {
        let sandbox = SandboxConfig {
            fuel_per_call: u64::MAX,
            epoch_tick_ms: 10_000,
            epoch_deadline_ticks: 1,
            epoch_enabled: true,
            ..test_sandbox()
        };
        let engine = sandbox.engine().unwrap();
        let services = Arc::new(PluginHostServices::default());
        let module = Module::new(&engine, loop_wasm()).unwrap();
        let mut plugin = PluginInstance::build(
            PathBuf::from("spin.wasm"),
            module,
            services,
            &sandbox,
        )
        .unwrap();
        let watchdog = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(80));
            engine.increment_epoch();
        });
        let result = plugin.call_event(PluginEvent::Init, &[]);
        watchdog.join().unwrap();
        let err = result.expect_err("infinite loop must be stopped by epoch");
        let message = format!("{err:#}").to_ascii_lowercase();
        assert!(
            message.contains("epoch") || message.contains("interrupt"),
            "expected epoch deadline trap, got: {message}"
        );
    }

    #[test]
    fn default_sandbox_budget_is_generous() {
        let sandbox = SandboxConfig::compat_default();
        assert!(sandbox.fuel_per_call >= 1_000_000_000);
        assert!(DEFAULT_EPOCH_TICK_MS.saturating_mul(8) >= 5_000);
        let sandbox = SandboxConfig::compat_default();
        assert!(sandbox.capabilities.allows(Capability::Http));
        assert!(sandbox.engine().is_ok());
    }

    #[test]
    fn load_rejects_unauthorized_capability() {
        let sandbox = SandboxConfig {
            capabilities: Arc::new(Capabilities::empty()),
            ..test_sandbox()
        };
        let services = Arc::new(PluginHostServices::default());
        let err = match PluginInstance::from_wasm_bytes(
            "http_user",
            &import_host_wasm("http_request", false),
            services,
            &sandbox,
        ) {
            Ok(_) => panic!("unauthorized http_request should be rejected"),
            Err(err) => err,
        };
        assert!(
            format!("{err:#}").contains("http"),
            "expected denied capability error: {err:#}"
        );
    }

    #[test]
    fn load_allows_whitelisted_capability() {
        let sandbox = SandboxConfig {
            capabilities: Arc::new(Capabilities::from_allowed([Capability::Http])),
            ..test_sandbox()
        };
        let services = Arc::new(PluginHostServices::default());
        assert!(
            PluginInstance::from_wasm_bytes(
                "http_user",
                &import_host_wasm("http_request", false),
                services,
                &sandbox
            )
            .is_ok()
        );
    }

    #[test]
    fn runtime_capability_gate_degrades_denied_host_call() {
        let sandbox = test_sandbox();
        let services = Arc::new(PluginHostServices::default());
        let mut plugin = PluginInstance::from_wasm_bytes(
            "config_reader",
            &import_host_wasm("config_read", true),
            services.clone(),
            &sandbox,
        )
        .unwrap();
        // 模拟加载后能力撤销，验证宿主函数运行期门禁兜底降级。
        plugin.store.data_mut().capabilities = Arc::new(Capabilities::empty());
        plugin
            .call_event(PluginEvent::Init, &[])
            .expect("denied host call should degrade, not trap the plugin");
        assert_eq!(services.counters().capability_denials.load(Ordering::Relaxed), 1);
    }
}
