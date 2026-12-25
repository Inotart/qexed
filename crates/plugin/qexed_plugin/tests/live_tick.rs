//! 实时 tick 驱动测试：插件系统按阶段执行、TickEvent 冷事件发布、卸载回滚。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use qexed_kernel::{
    Capabilities, EventPriority, KERNEL_API_VERSION, KernelError, Phase, Plugin, PluginContext,
    PluginManifest, PluginRuntime, Provides, Requires, SystemContext, SystemDescriptor, TickEvent,
};
use qexed_plugin::{PluginManager, StaticLoader};

fn manifest(id: &str) -> PluginManifest {
    PluginManifest {
        id: id.to_string(),
        version: "0.1.0".to_string(),
        api: KERNEL_API_VERSION.to_string(),
        runtime: PluginRuntime::Static,
        entry: None,
        dependencies: BTreeMap::new(),
        provides: Provides::default(),
        requires: Requires::default(),
        capabilities: Capabilities::default(),
    }
}

fn temp_base(label: &str) -> PathBuf {
    std::env::temp_dir().join(format!(
        "qexed_plugin_live_tick_{label}_{}_{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ))
}

struct TickPlugin {
    system_ticks: Arc<Mutex<Vec<u64>>>,
    event_ticks: Arc<Mutex<Vec<u64>>>,
}

impl Plugin for TickPlugin {
    fn on_register(&mut self, ctx: &mut PluginContext) -> Result<(), KernelError> {
        let system_ticks = self.system_ticks.clone();
        ctx.register_system_fn(
            Phase::Entities,
            SystemDescriptor::new("test.tick_system"),
            move |system_ctx: &mut SystemContext| {
                system_ticks.lock().unwrap().push(system_ctx.tick);
            },
        );
        let event_ticks = self.event_ticks.clone();
        ctx.subscribe_cold::<TickEvent, _>(EventPriority::Normal, move |event| {
            event_ticks.lock().unwrap().push(event.tick);
        });
        Ok(())
    }
}

#[test]
fn manager_run_tick_drives_systems_and_tick_event_and_unloads_cleanly() {
    let base = temp_base("driver");
    let plugins_dir = base.join("plugins");
    std::fs::create_dir_all(&plugins_dir).unwrap();
    let system_ticks = Arc::new(Mutex::new(Vec::new()));
    let event_ticks = Arc::new(Mutex::new(Vec::new()));
    let system_ticks_plugin = system_ticks.clone();
    let event_ticks_plugin = event_ticks.clone();

    let loader = StaticLoader::new();
    loader
        .register_builtin(manifest("test.ticker"), move || {
            Box::new(TickPlugin {
                system_ticks: system_ticks_plugin.clone(),
                event_ticks: event_ticks_plugin.clone(),
            })
        })
        .unwrap();
    let mut manager = PluginManager::new(&base);
    manager.add_loader(Box::new(loader));
    let report = manager.load_all(&plugins_dir).clone();
    assert!(report.is_enabled("test.ticker"), "report: {report:?}");
    assert_eq!(manager.tick(), 0);

    let first = manager.run_tick();
    let second = manager.run_tick();
    assert_eq!((first.tick, second.tick), (0, 1));
    assert_eq!(first.systems, 1);
    assert_eq!(manager.tick(), 2);
    assert_eq!(*system_ticks.lock().unwrap(), vec![0, 1]);
    assert_eq!(*event_ticks.lock().unwrap(), vec![0, 1]);

    let errors = manager.shutdown();
    assert!(errors.is_empty(), "shutdown errors: {errors:?}");
    // 卸载后系统与冷事件订阅均已回滚：继续 tick 不再调用插件。
    let after = manager.run_tick();
    assert_eq!(after.systems, 0);
    assert_eq!(*system_ticks.lock().unwrap(), vec![0, 1]);
    assert_eq!(*event_ticks.lock().unwrap(), vec![0, 1]);
    let _ = std::fs::remove_dir_all(&base);
}
