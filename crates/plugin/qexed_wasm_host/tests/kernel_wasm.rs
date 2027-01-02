//! 内核态 WASM 加载最小回归：模块实例化、宿主导入、区块生成、燃料上限与导出校验。
//!
//! 测试内以最小字节构造器生成合法核心 WASM 模块，不依赖外部 wat/wasm 工具链。

use qexed_kernel::ChunkSource;
use qexed_wasm_host::{EXPORT_GENERATE_CHUNK, EXPORT_MEMORY, WasmPlugin, WasmPluginConfig};

#[derive(Clone, Copy)]
enum ModuleKind {
    /// 导入 `host_chunk_output_write`，输出 `OK`；`x < 0` 时返回错误码 1。
    Simple,
    /// 导入 `host_chunk_output_write` + `host_dimension_copy`，输出当前维度 id。
    Dimension,
    /// 无限循环，用于验证 fuel 上限。
    Spin,
    /// 仅导出 memory，缺少 `qexed_generate_chunk`。
    MissingGenerate,
}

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

fn section(id: u8, body: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    uleb(body.len(), out);
    out.extend_from_slice(body);
}

fn name(text: &str, out: &mut Vec<u8>) {
    uleb(text.len(), out);
    out.extend_from_slice(text.as_bytes());
}

fn import(module: &str, field: &str, type_idx: usize, out: &mut Vec<u8>) {
    name(module, out);
    name(field, out);
    out.push(0x00);
    uleb(type_idx, out);
}

fn export(entry: &str, kind: u8, idx: usize, out: &mut Vec<u8>) {
    name(entry, out);
    out.push(kind);
    uleb(idx, out);
}

fn code_body(body: &[u8], out: &mut Vec<u8>) {
    uleb(body.len(), out);
    out.extend_from_slice(body);
}

fn simple_generate_body() -> Vec<u8> {
    let mut body = vec![0x00]; // 0 个局部变量
    // memory[0] = 'O', memory[1] = 'K'
    body.extend_from_slice(&[0x41, 0x00, 0x41, 0xcf, 0x00, 0x3a, 0x00, 0x00]);
    body.extend_from_slice(&[0x41, 0x01, 0x41, 0xcb, 0x00, 0x3a, 0x00, 0x00]);
    // host_chunk_output_write(0, 2); drop
    body.extend_from_slice(&[0x41, 0x00, 0x41, 0x02, 0x10, 0x00, 0x1a]);
    // if x < 0 { return 1 }
    body.extend_from_slice(&[0x20, 0x00, 0x41, 0x00, 0x48]);
    body.extend_from_slice(&[0x04, 0x40, 0x41, 0x01, 0x0f, 0x0b]);
    body.extend_from_slice(&[0x41, 0x00, 0x0b]);
    body
}

fn dimension_generate_body() -> Vec<u8> {
    let mut body = vec![0x01, 0x01, 0x7f]; // 1 个 i32 局部变量
    // len = host_dimension_copy(0, 64); local.set 0
    body.extend_from_slice(&[0x41, 0x00, 0x41, 0xc0, 0x00, 0x10, 0x01, 0x21, 0x00]);
    // host_chunk_output_write(0, len); drop
    body.extend_from_slice(&[0x41, 0x00, 0x20, 0x00, 0x10, 0x00, 0x1a]);
    body.extend_from_slice(&[0x41, 0x00, 0x0b]);
    body
}

fn spin_generate_body() -> Vec<u8> {
    let mut body = vec![0x00];
    body.extend_from_slice(&[0x03, 0x40, 0x0c, 0x00, 0x0b]);
    body.extend_from_slice(&[0x41, 0x00, 0x0b]);
    body
}

fn lifecycle_body() -> Vec<u8> {
    vec![0x00, 0x41, 0x00, 0x0b]
}

fn wasm_module(kind: ModuleKind) -> Vec<u8> {
    let mut out = vec![0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];

    // type 0: (i32, i32) -> i32；type 1: () -> i32
    let mut types = Vec::new();
    uleb(2, &mut types);
    types.extend_from_slice(&[0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f]);
    types.extend_from_slice(&[0x60, 0x00, 0x01, 0x7f]);
    section(1, &types, &mut out);

    let import_count = match kind {
        ModuleKind::Simple => 1,
        ModuleKind::Dimension => 2,
        ModuleKind::Spin | ModuleKind::MissingGenerate => 0,
    };
    if import_count > 0 {
        let mut imports = Vec::new();
        uleb(import_count, &mut imports);
        import("qexed", "host_chunk_output_write", 0, &mut imports);
        if matches!(kind, ModuleKind::Dimension) {
            import("qexed", "host_dimension_copy", 0, &mut imports);
        }
        section(2, &imports, &mut out);
    }

    let with_lifecycle = matches!(kind, ModuleKind::Simple | ModuleKind::Dimension);
    let func_count = if matches!(kind, ModuleKind::MissingGenerate) {
        0
    } else if with_lifecycle {
        5
    } else {
        1
    };
    let mut funcs = Vec::new();
    uleb(func_count, &mut funcs);
    if func_count > 0 {
        funcs.push(0x00); // qexed_generate_chunk
        funcs.extend(std::iter::repeat_n(0x01, func_count - 1)); // 可选生命周期导出
    }
    section(3, &funcs, &mut out);

    let mut memory = Vec::new();
    uleb(1, &mut memory);
    memory.extend_from_slice(&[0x00, 0x01]); // 1 页线性内存
    section(5, &memory, &mut out);

    let mut exports = Vec::new();
    uleb(1 + func_count, &mut exports);
    export(EXPORT_MEMORY, 0x02, 0, &mut exports);
    if func_count > 0 {
        export(EXPORT_GENERATE_CHUNK, 0x00, import_count, &mut exports);
        if with_lifecycle {
            for (offset, entry) in [
                "qexed_plugin_register",
                "qexed_plugin_enable",
                "qexed_plugin_disable",
                "qexed_plugin_unload",
            ]
            .iter()
            .enumerate()
            {
                export(entry, 0x00, import_count + 1 + offset, &mut exports);
            }
        }
    }
    section(7, &exports, &mut out);

    if func_count > 0 {
        let mut codes = Vec::new();
        uleb(func_count, &mut codes);
        let generate = match kind {
            ModuleKind::Simple | ModuleKind::MissingGenerate => simple_generate_body(),
            ModuleKind::Dimension => dimension_generate_body(),
            ModuleKind::Spin => spin_generate_body(),
        };
        code_body(&generate, &mut codes);
        for _ in 1..func_count {
            code_body(&lifecycle_body(), &mut codes);
        }
        section(10, &codes, &mut out);
    }

    out
}

#[test]
fn instantiates_in_kernel_and_generates_chunks_through_host_imports() {
    let plugin = WasmPlugin::new(
        WasmPluginConfig::new("test.simple")
            .with_seed(42)
            .with_dimension("minecraft:overworld"),
        &wasm_module(ModuleKind::Simple),
    )
    .expect("instantiate minimal wasm plugin");
    let source = plugin.source();
    assert_eq!(plugin.id(), "test.simple");
    assert_eq!(source.id(), "test.simple");
    assert_eq!(source.generate_chunk(3, -4).unwrap(), b"OK");
    assert_eq!(source.generate_chunk_in("minecraft:the_nether", 0, 0).unwrap(), b"OK");
    assert!(
        source
            .generate_chunk(-1, 0)
            .unwrap_err()
            .contains("error code 1")
    );

    let dim = WasmPlugin::new(
        WasmPluginConfig::new("test.dimension"),
        &wasm_module(ModuleKind::Dimension),
    )
    .expect("instantiate dimension wasm plugin");
    assert_eq!(
        dim.source()
            .generate_chunk_in("minecraft:the_nether", 1, 2)
            .unwrap(),
        b"minecraft:the_nether"
    );
}

#[test]
fn rejects_invalid_module_missing_export_and_exhausted_fuel() {
    let err = WasmPlugin::new(WasmPluginConfig::new("bad.magic"), b"not a wasm module")
        .err()
        .expect("invalid wasm must be rejected");
    assert!(err.contains("compile wasm module failed"), "{err}");

    let err = WasmPlugin::new(
        WasmPluginConfig::new("missing.export"),
        &wasm_module(ModuleKind::MissingGenerate),
    )
    .err()
    .expect("missing export must be rejected");
    assert!(err.contains(EXPORT_GENERATE_CHUNK), "{err}");

    let spin = WasmPlugin::new(
        WasmPluginConfig::new("spin").with_fuel_per_call(10_000),
        &wasm_module(ModuleKind::Spin),
    )
    .expect("instantiate spin wasm plugin");
    let err = spin.source().generate_chunk(0, 0).unwrap_err();
    assert!(err.contains("fuel") || err.contains("trapped"), "{err}");
    // 燃料按调用重置：耗尽后同一实例仍可被再次调用并再次耗尽，不会污染后续调用。
    let err = spin.source().generate_chunk(1, 1).unwrap_err();
    assert!(err.contains("fuel") || err.contains("trapped"), "{err}");
}
