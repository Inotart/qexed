//! 由 folded stack 文本生成简易 SVG / HTML 火焰图（无外部依赖，可直接用浏览器打开）。

use std::collections::BTreeMap;

use crate::profiler::{FoldedStack, ProfileResult};

#[derive(Debug, Default)]
struct Node {
    samples: u64,
    children: BTreeMap<String, Node>,
}

impl Node {
    fn insert(&mut self, frames: &[&str], count: u64) {
        self.samples += count;
        if let Some((head, tail)) = frames.split_first() {
            self.children
                .entry((*head).to_string())
                .or_default()
                .insert(tail, count);
        }
    }
}

fn escape_xml(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&apos;".to_string(),
            _ => c.to_string(),
        })
        .collect()
}

fn color_for(label: &str) -> String {
    let hash = label.bytes().fold(2166136261_u32, |acc, b| {
        (acc ^ b as u32).wrapping_mul(16777619)
    });
    let hue = 8 + (hash % 42);
    let light = 48 + ((hash >> 8) % 18);
    format!("hsl({hue}, 78%, {light}%)")
}

fn truncate(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

pub fn render_svg(profile: &ProfileResult, title: &str) -> Option<String> {
    if profile.samples_collected == 0 || profile.folded_text.is_empty() {
        return None;
    }
    let mut root = Node::default();
    for line in profile.folded_text.lines() {
        let Some((stack, count_text)) = line.rsplit_once(' ') else {
            continue;
        };
        let Ok(count) = count_text.parse::<u64>() else {
            continue;
        };
        let frames: Vec<&str> = stack.split(';').collect();
        root.insert(&frames, count);
    }
    if root.samples == 0 {
        return None;
    }

    let width = 1200.0_f64;
    let frame_h = 20.0_f64;
    let top_margin = 40.0_f64;
    let max_depth = depth(&root);
    let height = top_margin + (max_depth as f64 + 1.0) * frame_h + 18.0;
    let total = root.samples as f64;
    let scale = width / total;

    let mut svg = String::new();
    svg.push_str(&format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}\" height=\"{}\" viewBox=\"0 0 {} {}\" font-family=\"ui-monospace, Consolas, monospace\" font-size=\"11\">\n",
        width as u32, height as u32, width as u32, height as u32
    ));
    svg.push_str(&format!(
        "<rect width=\"{}\" height=\"{}\" fill=\"#1e1e24\"/>\n",
        width as u32, height as u32
    ));
    svg.push_str(&format!(
        "<text x=\"10\" y=\"20\" fill=\"#f2f2f2\" font-size=\"13\">{}</text>\n",
        escape_xml(title)
    ));
    svg.push_str(&format!(
        "<text x=\"10\" y=\"34\" fill=\"#b8b8c4\" font-size=\"10\">{} samples @ {} Hz, {} ms, symbolication={}</text>\n",
        profile.samples_collected,
        profile.sample_hz,
        profile.elapsed_ms,
        profile.symbolication.as_str()
    ));

    let children: Vec<(&String, &Node)> = root.children.iter().collect();
    let mut x = 0.0_f64;
    for (label, node) in children {
        let w = node.samples as f64 * scale;
        draw_node(
            &mut svg, label, node, x, top_margin, w, frame_h, scale, label,
        );
        x += w;
    }
    svg.push_str("</svg>\n");
    Some(svg)
}

fn depth(node: &Node) -> usize {
    node.children
        .values()
        .map(|child| 1 + depth(child))
        .max()
        .unwrap_or(0)
}

#[allow(clippy::too_many_arguments)]
fn draw_node(
    svg: &mut String,
    label: &str,
    node: &Node,
    x: f64,
    y: f64,
    width: f64,
    frame_h: f64,
    scale: f64,
    path: &str,
) {
    if width < 0.2 {
        return;
    }
    let pct = width / 1200.0 * 100.0;
    let color = color_for(label);
    svg.push_str(&format!(
        "<g><title>{}&#10;{} samples ({:.2}%)</title><rect x=\"{:.2}\" y=\"{:.2}\" width=\"{:.2}\" height=\"{:.2}\" fill=\"{}\" stroke=\"#1e1e24\" stroke-width=\"0.6\" rx=\"2\"/>",
        escape_xml(path),
        node.samples,
        pct,
        x,
        y,
        width,
        frame_h - 1.0,
        color
    ));
    if width >= 34.0 {
        let max_chars = ((width - 8.0) / 6.4) as usize;
        svg.push_str(&format!(
            "<text x=\"{:.2}\" y=\"{:.2}\" fill=\"#111114\" pointer-events=\"none\">{}</text>",
            x + 4.0,
            y + frame_h * 0.72,
            escape_xml(&truncate(label, max_chars))
        ));
    }
    svg.push_str("</g>\n");

    let mut child_x = x;
    let mut children: Vec<(&String, &Node)> = node.children.iter().collect();
    children.sort_by(|a, b| b.1.samples.cmp(&a.1.samples).then_with(|| a.0.cmp(b.0)));
    for (child_label, child) in children {
        let child_w = child.samples as f64 * scale;
        draw_node(
            svg,
            child_label,
            child,
            child_x,
            y + frame_h,
            child_w,
            frame_h,
            scale,
            &format!("{path};{child_label}"),
        );
        child_x += child_w;
    }
}

pub fn render_html(
    profile: &ProfileResult,
    svg: Option<&str>,
    title: &str,
    generated_at: &str,
) -> String {
    let top_rows = profile
        .top_stacks
        .iter()
        .take(20)
        .map(|s| {
            format!(
                "<tr><td class=\"num\">{}</td><td class=\"num\">{:.2}%</td><td class=\"stack\">{}</td></tr>",
                s.samples,
                s.percent,
                escape_xml(&s.stack)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let limits = profile
        .limitations
        .iter()
        .map(|l| format!("<li>{}</li>", escape_xml(l)))
        .collect::<Vec<_>>()
        .join("\n");
    let notes = profile
        .notes
        .iter()
        .map(|n| format!("<li>{}</li>", escape_xml(n)))
        .collect::<Vec<_>>()
        .join("\n");
    let flame = svg.unwrap_or("<p class=\"warn\">无采样数据，未生成火焰图。</p>");
    format!(
        "<!DOCTYPE html>\n<html lang=\"zh-CN\"><head><meta charset=\"utf-8\"><title>{}</title>\
<style>body{{font-family:system-ui,-apple-system,Segoe UI,sans-serif;background:#141419;color:#e8e8ee;margin:24px;line-height:1.5}}h1,h2{{color:#ffd08a}}table{{border-collapse:collapse;width:100%;margin:12px 0}}th,td{{border:1px solid #3a3a46;padding:6px 8px;text-align:left;font-size:13px}}th{{background:#262630}}.num{{text-align:right;white-space:nowrap}}.stack{{font-family:ui-monospace,Consolas,monospace;word-break:break-all;font-size:11px}}.warn{{color:#ff9d9d}}.svgbox{{overflow-x:auto;background:#1e1e24;border:1px solid #3a3a46}}li{{margin:4px 0}}</style>\
</head><body><h1>{}</h1><p>生成时间：{} · 采样器：{} · {} samples @ {} Hz · 时长 {} ms · 符号状态：{}</p>\
<h2>CPU 火焰图（采样，非内核级）</h2><div class=\"svgbox\">{}</div>\
<h2>Top Folded Stacks</h2><table><thead><tr><th class=\"num\">Samples</th><th class=\"num\">占比</th><th>Stack</th></tr></thead><tbody>{}</tbody></table>\
<h2>采样精度与限制</h2><ul>{}</ul>\
<h2>本次采样备注</h2><ul>{}</ul></body></html>\n",
        escape_xml(title),
        escape_xml(title),
        escape_xml(generated_at),
        escape_xml(&profile.kind),
        profile.samples_collected,
        profile.sample_hz,
        profile.elapsed_ms,
        profile.symbolication.as_str(),
        flame,
        top_rows,
        limits,
        notes,
    )
}

/// 供报告使用的顶层 folded stack 摘要（避免整份文本塞进 JSON）。
pub fn top_stacks(profile: &ProfileResult, limit: usize) -> Vec<FoldedStack> {
    profile.top_stacks.iter().take(limit).cloned().collect()
}
