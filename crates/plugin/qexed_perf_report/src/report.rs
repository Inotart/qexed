//! 顶层报告模型与 JSON / Markdown / HTML 输出。

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::json;

use crate::env::Environment;
use crate::flamegraph;
use crate::model::{SCHEMA_VERSION, ScenarioEntry, Summary, summarize};
use crate::profiler::{FoldedStack, OfflineProfilers, ProfileResult, Symbolication};

#[derive(Debug, Clone, Serialize)]
pub struct FlamegraphFiles {
    pub folded: Option<String>,
    pub svg: Option<String>,
    pub html: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfilerSection {
    pub offline_profilers: OfflineProfilers,
    pub kind: String,
    pub backend: String,
    pub sample_hz: u32,
    pub samples_collected: usize,
    pub elapsed_ms: u64,
    pub symbolication: Symbolication,
    pub named_frames: u64,
    pub address_frames: u64,
    pub phase_counts: BTreeMap<String, u64>,
    pub top_stacks: Vec<FoldedStack>,
    pub notes: Vec<String>,
    pub limitations: Vec<String>,
    pub files: FlamegraphFiles,
}

#[derive(Debug, Clone, Serialize)]
pub struct PerfReport {
    pub schema_version: &'static str,
    pub generated_at: String,
    pub environment: Environment,
    pub summary: Summary,
    pub sources: Vec<String>,
    pub gate_reference: Vec<String>,
    pub profiler: ProfilerSection,
    pub scenarios: Vec<ScenarioEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct OutputPaths {
    pub out_dir: String,
    pub json: PathBuf,
    pub markdown: PathBuf,
    pub html: PathBuf,
    pub folded: Option<PathBuf>,
    pub svg: Option<PathBuf>,
    pub flamegraph_html: Option<PathBuf>,
    pub bench_jsonl: Option<PathBuf>,
}

impl PerfReport {
    pub fn new(
        environment: Environment,
        scenarios: Vec<ScenarioEntry>,
        sources: Vec<String>,
        profile: &ProfileResult,
        offline_profilers: OfflineProfilers,
    ) -> Self {
        let generated_at = environment.generated_at.clone();
        let summary = summarize(&scenarios);
        Self {
            schema_version: SCHEMA_VERSION,
            generated_at,
            environment,
            summary,
            sources,
            gate_reference: vec![
                "playworld_bench --strict p99 门禁（PLAYWORLD_BENCH.md）：chunk-encode 2.0ms、chunk-stream 50ms、block-edit-persist 10ms、play-tick 10ms、entity-sync 20ms、external-bridge 10ms+注入延迟、active-play/chaos-play 10ms（debug 构建放宽至 20ms）".to_string(),
                "block-edit-persist cached 模式写放大硬门禁 ≤2.0×；invariants_ok 为硬门禁".to_string(),
                "20 TPS 对应 50ms/tick 预算，TPS 估算为 min(20, 1000/max(p99_ms,50))，与 play-tick 口径一致".to_string(),
            ],
            profiler: ProfilerSection {
                offline_profilers,
                kind: profile.kind.clone(),
                backend: profile.backend.clone(),
                sample_hz: profile.sample_hz,
                samples_collected: profile.samples_collected,
                elapsed_ms: profile.elapsed_ms,
                symbolication: profile.symbolication,
                named_frames: profile.named_frames,
                address_frames: profile.address_frames,
                phase_counts: profile.phase_counts.clone(),
                top_stacks: flamegraph::top_stacks(profile, 20),
                notes: profile.notes.clone(),
                limitations: profile.limitations.clone(),
                files: FlamegraphFiles {
                    folded: None,
                    svg: None,
                    html: None,
                },
            },
            scenarios,
        }
    }

    pub fn render_markdown(&self) -> String {
        let e = &self.environment;
        let s = &self.summary;
        let p = &self.profiler;
        let mut md = String::new();
        md.push_str("# Qexed 性能报告\n\n");
        md.push_str(&format!(
            "- schema_version: `{}`\n- 生成时间（ISO8601）: `{}`\n- 场景数: {}（通过 {} / 未通过 {}）\n- 最差 p99: {} ms · 最低估算 TPS: {}\n- 数据来源: {}\n\n",
            self.schema_version,
            self.generated_at,
            s.scenario_count,
            s.passed,
            s.failed,
            fmt_f64(s.worst_p99_ms, 3),
            fmt_f64(s.min_tps, 2),
            self.sources.iter().map(|x| format!("`{x}`")).collect::<Vec<_>>().join(", ")
        ));

        md.push_str("## 1. 硬件与运行环境\n\n");
        md.push_str("| 指标 | 实测值 |\n|---|---|\n");
        md.push_str(&format!(
            "| 逻辑核心数（available_parallelism） | {} |\n",
            e.logical_cores
        ));
        md.push_str(&format!(
            "| 进程亲和逻辑核心数 | {} |\n",
            fmt_usize(e.affinity_logical_cores)
        ));
        md.push_str(&format!(
            "| CPU 型号 | {} |\n",
            fmt_str(e.cpu_model.as_deref())
        ));
        md.push_str(&format!("| CPU 架构 | `{}` |\n", e.cpu_arch));
        md.push_str(&format!(
            "| 操作系统 | `{}`{} |\n",
            e.os,
            e.os_version
                .as_deref()
                .map(|v| format!(" ({v})"))
                .unwrap_or_default()
        ));
        md.push_str(&format!(
            "| 总内存（GB） | {} |\n",
            fmt_f64(e.total_memory_gb, 3)
        ));
        md.push_str(&format!(
            "| 进程 RSS（GB） | {} |\n",
            fmt_f64(e.process_rss_gb, 3)
        ));
        md.push_str(&format!(
            "| 进程峰值内存（GB） | {} |\n",
            fmt_f64(e.process_peak_rss_gb, 3)
        ));
        md.push_str(&format!(
            "| Rust 版本 | {} |\n",
            fmt_str(e.rust_version.as_deref())
        ));
        md.push_str(&format!(
            "| rustc host | {} |\n",
            fmt_str(e.rustc_host.as_deref())
        ));
        md.push_str(&format!("| 构建 profile | `{}` |\n", e.profile));
        md.push_str(&format!(
            "| 报告工作目录 | {} |\n\n",
            fmt_str(e.cwd.as_deref())
        ));
        md.push_str(&format!("> 内存采集口径：`{}`\n\n", e.memory_source));

        md.push_str("## 2. 各测试/场景的输入数据规模\n\n");
        md.push_str("| 场景 | 来源 | 玩家数 | 区块数 | 视距 | 方块编辑数 | tick 数 | 实体数 | 字节数 | 帧数 | 其它规模计数 |\n");
        md.push_str("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---|\n");
        for entry in &self.scenarios {
            let scale = &entry.input_scale;
            let extras = if scale.extra.is_empty() {
                String::new()
            } else {
                scale
                    .extra
                    .iter()
                    .take(8)
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            md.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
                md_escape(&entry.scenario),
                md_escape(&entry.source),
                fmt_u64(scale.players),
                fmt_u64(scale.chunks),
                fmt_i64(scale.view_radius),
                fmt_u64(scale.edits),
                fmt_u64(scale.ticks),
                fmt_u64(scale.entities),
                fmt_u64(scale.bytes),
                fmt_u64(scale.frames),
                md_escape(&extras)
            ));
        }
        md.push('\n');

        md.push_str("## 3. 延迟、吞吐与门禁\n\n");
        md.push_str("| 场景 | avg ms | p50 ms | p95 ms | p99 ms | p999 ms | max ms | TPS | 写放大 | 帧数 | p99 门禁 ms | 写放大上限 | 不变量 | 通过 |\n");
        md.push_str("|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|:---:|:---:|\n");
        for entry in &self.scenarios {
            let l = &entry.latency_ms;
            let t = &entry.throughput;
            let g = &entry.gate;
            md.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | **{}** |\n",
                md_escape(&entry.scenario),
                fmt_f64(l.avg, 4),
                fmt_f64(l.p50, 4),
                fmt_f64(l.p95, 4),
                fmt_f64(l.p99, 4),
                fmt_f64(l.p999, 4),
                fmt_f64(l.max, 4),
                fmt_f64(t.tps, 2),
                fmt_f64(t.write_amplification, 3),
                fmt_u64(t.frames),
                fmt_f64(g.strict_limit_ms, 2),
                fmt_f64(g.write_amplification_limit, 2),
                fmt_bool(g.invariants_ok),
                if g.pass { "PASS" } else { "FAIL" }
            ));
        }
        md.push('\n');
        md.push_str("### 门禁口径\n\n");
        for line in &self.gate_reference {
            md.push_str(&format!("- {line}\n"));
        }
        md.push_str("\n### TPS / 吞吐推导说明\n\n");
        for entry in &self.scenarios {
            if let Some(basis) = &entry.throughput.tps_basis {
                md.push_str(&format!("- `{}` TPS：{}\n", entry.scenario, basis));
            }
            if let Some(basis) = &entry.throughput.derived_ops_basis {
                md.push_str(&format!(
                    "- `{}` 推导吞吐：{:.2} ops/s（{}）\n",
                    entry.scenario,
                    entry.throughput.derived_ops_per_sec.unwrap_or(0.0),
                    basis
                ));
            }
            if let Some(detail) = &entry.detail {
                md.push_str(&format!(
                    "- `{}` 备注：{}\n",
                    entry.scenario,
                    md_escape(detail)
                ));
            }
        }
        md.push('\n');

        md.push_str("## 4. CPU 火焰图与采样精度\n\n");
        md.push_str(&format!(
            "- 离线缓存探测：cache_root=`{}`，pprof={}，flamegraph={}\n",
            fmt_str(p.offline_profilers.cache_root.as_deref()),
            fmt_list(&p.offline_profilers.pprof_crates),
            fmt_list(&p.offline_profilers.flamegraph_crates)
        ));
        md.push_str(&format!(
            "- 选用采样器：`{}`\n",
            p.offline_profilers.selected
        ));
        md.push_str(&format!("- 调用栈后端：`{}`\n", p.backend));
        md.push_str(&format!(
            "- 采样结果：{} samples @ {} Hz，时长 {} ms，符号状态 `{}`（命名帧 {} / 地址帧 {}）\n",
            p.samples_collected,
            p.sample_hz,
            p.elapsed_ms,
            p.symbolication.as_str(),
            p.named_frames,
            p.address_frames
        ));
        match (&p.files.svg, &p.files.folded, &p.files.html) {
            (Some(svg), Some(folded), Some(html)) => {
                md.push_str(&format!(
                    "- 火焰图文件：[SVG]({svg}) · [Folded Stack]({folded}) · [HTML]({html})\n"
                ));
            }
            _ => md.push_str("- 无有效 CPU 样本，未生成火焰图文件。\n"),
        }
        if !p.notes.is_empty() {
            md.push_str("\n### 采样备注\n\n");
            for note in &p.notes {
                md.push_str(&format!("- {note}\n"));
            }
        }
        md.push_str("\n### 采样精度与限制（如实说明）\n\n");
        for limit in &p.limitations {
            md.push_str(&format!("- {limit}\n"));
        }
        if !p.top_stacks.is_empty() {
            md.push_str("\n### Top Folded Stacks\n\n```text\n");
            for stack in p.top_stacks.iter().take(10) {
                let frames: Vec<&str> = stack.stack.split(';').collect();
                let short = if frames.len() > 6 {
                    format!("{};…", frames[..6].join(";"))
                } else {
                    stack.stack.clone()
                };
                md.push_str(&format!(
                    "{:.2}% ({} samples) {}\n",
                    stack.percent, stack.samples, short
                ));
            }
            md.push_str("```\n");
        }
        md
    }

    pub fn render_html(&self, profile: &ProfileResult) -> String {
        let flame_svg = flamegraph::render_svg(profile, "Qexed CPU Flamegraph").unwrap_or_default();
        let mut rows = String::new();
        for entry in &self.scenarios {
            let scale = &entry.input_scale;
            let l = &entry.latency_ms;
            let t = &entry.throughput;
            let g = &entry.gate;
            rows.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td><b>{}</b></td></tr>\n",
                md_escape(&entry.scenario),
                fmt_u64(scale.players),
                fmt_u64(scale.chunks),
                fmt_i64(scale.view_radius),
                fmt_u64(scale.edits),
                fmt_u64(scale.ticks),
                fmt_u64(scale.entities),
                fmt_u64(scale.bytes),
                fmt_f64(l.avg, 4),
                fmt_f64(l.p50, 4),
                fmt_f64(l.p95, 4),
                fmt_f64(l.p99, 4),
                fmt_f64(l.p999, 4),
                fmt_f64(l.max, 4),
                fmt_f64(t.tps, 2),
                fmt_f64(t.write_amplification, 3),
                fmt_bool(g.invariants_ok),
                fmt_f64(g.strict_limit_ms, 2),
                if g.pass { "PASS" } else { "FAIL" }
            ));
        }
        let env_rows = [
            ("逻辑核心数", self.environment.logical_cores.to_string()),
            (
                "进程亲和逻辑核心数",
                fmt_usize(self.environment.affinity_logical_cores),
            ),
            ("CPU 型号", fmt_str(self.environment.cpu_model.as_deref())),
            ("CPU 架构", self.environment.cpu_arch.clone()),
            (
                "OS",
                format!(
                    "{} {}",
                    self.environment.os,
                    fmt_str(self.environment.os_version.as_deref())
                ),
            ),
            ("总内存 (GB)", fmt_f64(self.environment.total_memory_gb, 3)),
            ("进程 RSS (GB)", fmt_f64(self.environment.process_rss_gb, 3)),
            (
                "进程峰值内存 (GB)",
                fmt_f64(self.environment.process_peak_rss_gb, 3),
            ),
            (
                "Rust 版本",
                fmt_str(self.environment.rust_version.as_deref()),
            ),
            ("构建 profile", self.environment.profile.to_string()),
            ("生成时间 (ISO8601)", self.generated_at.clone()),
        ]
        .iter()
        .map(|(k, v)| format!("<tr><th>{k}</th><td>{}</td></tr>", md_escape(v)))
        .collect::<Vec<_>>()
        .join("\n");
        let limits = self
            .profiler
            .limitations
            .iter()
            .map(|x| format!("<li>{}</li>", md_escape(x)))
            .collect::<Vec<_>>()
            .join("\n");
        let notes = self
            .profiler
            .notes
            .iter()
            .map(|x| format!("<li>{}</li>", md_escape(x)))
            .collect::<Vec<_>>()
            .join("\n");
        let links = match (&self.profiler.files.svg, &self.profiler.files.folded) {
            (Some(svg), Some(folded)) => format!(
                "<p><a href=\"{svg}\">flamegraph.svg</a> · <a href=\"{folded}\">flamegraph.folded</a></p>"
            ),
            _ => "<p class=\"warn\">无 CPU 样本，未生成火焰图文件。</p>".to_string(),
        };
        format!(
            "<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>Qexed 性能报告</title>\
<style>body{{font-family:system-ui,-apple-system,Segoe UI,sans-serif;background:#141419;color:#e8e8ee;margin:24px;line-height:1.5}}h1,h2{{color:#ffd08a}}table{{border-collapse:collapse;width:100%;margin:12px 0;font-size:12px}}th,td{{border:1px solid #3a3a46;padding:5px 7px;text-align:left;white-space:nowrap}}th{{background:#262630}}.svgbox{{overflow-x:auto;background:#1e1e24;border:1px solid #3a3a46}}.warn{{color:#ff9d9d}}</style>\
</head><body><h1>Qexed 性能报告</h1><p>schema_version={} · 场景 {}（通过 {} / 未通过 {}）· 最差 p99 {} ms</p>\
<h2>1. 硬件与运行环境</h2><table>{}</table><p>内存口径：{}</p>\
<h2>2 &amp; 3. 场景规模、延迟、吞吐与门禁</h2>\
<table><thead><tr><th>场景</th><th>玩家</th><th>区块</th><th>视距</th><th>编辑</th><th>tick</th><th>实体</th><th>字节</th><th>avg</th><th>p50</th><th>p95</th><th>p99</th><th>p999</th><th>max</th><th>TPS</th><th>写放大</th><th>不变量</th><th>p99门槛</th><th>结果</th></tr></thead><tbody>{}</tbody></table>\
<h2>4. CPU 火焰图（采样）</h2><p>采样器：{} · {} samples @ {} Hz · {} ms · symbolication={}</p>{}\
<div class=\"svgbox\">{}</div><h3>采样精度与限制</h3><ul>{}</ul><h3>采样备注</h3><ul>{}</ul>\
</body></html>\n",
            self.schema_version,
            self.summary.scenario_count,
            self.summary.passed,
            self.summary.failed,
            fmt_f64(self.summary.worst_p99_ms, 3),
            env_rows,
            md_escape(&self.environment.memory_source),
            rows,
            md_escape(&self.profiler.backend),
            self.profiler.samples_collected,
            self.profiler.sample_hz,
            self.profiler.elapsed_ms,
            self.profiler.symbolication.as_str(),
            links,
            flame_svg,
            limits,
            notes,
        )
    }

    /// 写出 JSON + Markdown + HTML + 火焰图产物。
    pub fn write_outputs(
        &mut self,
        profile: &ProfileResult,
        out_dir: &Path,
        bench_jsonl: Option<&str>,
    ) -> Result<OutputPaths, String> {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("cannot create out dir `{}`: {e}", out_dir.display()))?;
        let svg = flamegraph::render_svg(profile, "Qexed CPU Flamegraph (sampled)");
        let paths = OutputPaths {
            out_dir: out_dir.to_string_lossy().into_owned(),
            json: out_dir.join("report.json"),
            markdown: out_dir.join("report.md"),
            html: out_dir.join("report.html"),
            folded: svg.as_ref().map(|_| out_dir.join("flamegraph.folded")),
            svg: svg.as_ref().map(|_| out_dir.join("flamegraph.svg")),
            flamegraph_html: svg.as_ref().map(|_| out_dir.join("flamegraph.html")),
            bench_jsonl: bench_jsonl.map(|_| out_dir.join("bench_scenarios.jsonl")),
        };
        self.profiler.files = FlamegraphFiles {
            folded: paths
                .folded
                .as_ref()
                .map(|_| "flamegraph.folded".to_string()),
            svg: paths.svg.as_ref().map(|_| "flamegraph.svg".to_string()),
            html: paths
                .flamegraph_html
                .as_ref()
                .map(|_| "flamegraph.html".to_string()),
        };
        let json_text =
            serde_json::to_string_pretty(self).map_err(|e| format!("serialize PerfReport: {e}"))?;
        fs::write(&paths.json, json_text)
            .map_err(|e| format!("write `{}`: {e}", paths.json.display()))?;
        fs::write(&paths.markdown, self.render_markdown())
            .map_err(|e| format!("write `{}`: {e}", paths.markdown.display()))?;
        fs::write(&paths.html, self.render_html(profile))
            .map_err(|e| format!("write `{}`: {e}", paths.html.display()))?;
        if let (Some(folded_path), Some(svg_path), Some(html_path)) =
            (&paths.folded, &paths.svg, &paths.flamegraph_html)
            && let Some(svg_text) = &svg
        {
            fs::write(folded_path, &profile.folded_text)
                .map_err(|e| format!("write `{}`: {e}", folded_path.display()))?;
            fs::write(svg_path, svg_text)
                .map_err(|e| format!("write `{}`: {e}", svg_path.display()))?;
            fs::write(
                html_path,
                flamegraph::render_html(
                    profile,
                    Some(svg_text),
                    "Qexed CPU Flamegraph (sampled)",
                    &self.generated_at,
                ),
            )
            .map_err(|e| format!("write `{}`: {e}", html_path.display()))?;
        }
        if let (Some(path), Some(jsonl)) = (&paths.bench_jsonl, bench_jsonl) {
            fs::write(path, jsonl).map_err(|e| format!("write `{}`: {e}", path.display()))?;
        }
        Ok(paths)
    }
}

fn fmt_str(value: Option<&str>) -> String {
    value.map(str::to_string).unwrap_or_else(|| "—".to_string())
}

fn fmt_usize(value: Option<usize>) -> String {
    value
        .map(|v| v.to_string())
        .unwrap_or_else(|| "—".to_string())
}

fn fmt_u64(value: Option<u64>) -> String {
    value
        .map(|v| v.to_string())
        .unwrap_or_else(|| "—".to_string())
}

fn fmt_i64(value: Option<i64>) -> String {
    value
        .map(|v| v.to_string())
        .unwrap_or_else(|| "—".to_string())
}

fn fmt_f64(value: Option<f64>, digits: usize) -> String {
    value
        .map(|v| format!("{v:.digits$}"))
        .unwrap_or_else(|| "—".to_string())
}

fn fmt_bool(value: Option<bool>) -> String {
    value
        .map(|v| if v { "true" } else { "false" }.to_string())
        .unwrap_or_else(|| "—".to_string())
}

fn fmt_list(values: &[String]) -> String {
    if values.is_empty() {
        "[]".to_string()
    } else {
        format!("[{}]", values.join(", "))
    }
}

fn md_escape(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// JSON 摘要行（供 CLI 通过 qexed_log::stdout_line 输出）。
pub fn summary_line(paths: &OutputPaths, report: &PerfReport) -> String {
    json!({
        "out_dir": paths.out_dir,
        "json": paths.json.to_string_lossy(),
        "markdown": paths.markdown.to_string_lossy(),
        "html": paths.html.to_string_lossy(),
        "svg": paths.svg.as_ref().map(|p| p.to_string_lossy()),
        "folded": paths.folded.as_ref().map(|p| p.to_string_lossy()),
        "scenarios": report.summary.scenario_count,
        "passed": report.summary.passed,
        "failed": report.summary.failed,
        "samples": report.profiler.samples_collected,
        "logical_cores": report.environment.logical_cores,
        "cpu_model": report.environment.cpu_model,
        "total_memory_gb": report.environment.total_memory_gb,
        "process_rss_gb": report.environment.process_rss_gb,
        "generated_at": report.generated_at,
    })
    .to_string()
}
