#!/usr/bin/env python3
"""Qexed 性能报告发布机器人（零 Actions Secrets，仅 stdlib）。

认证完全使用 Actions 内置 `GITHUB_TOKEN`（其身份为 `github-actions[bot]` 的 installation
token），不读取 PEM、不签发 JWT、不依赖任何自定义 Secret。

用户规定：
1. PR 时：只在 PR 评论区输出性能报告（摘要 + 关键指标 + 火焰图/Artifact 链接），
   不改 README、不改仓库内任何已跟踪文件；由两段式 `workflow_run` 完成，兼容 fork PR。
2. PR 合并后：使用 Git Data API 直接在 r1 分支创建 commit（不创建 PR），更新
   docs/perf/ 内的 report.md / report.json / flamegraph.svg；author 与 committer
   均显式为 `github-actions[bot]`（不是 qexed[bot]，因免 Secrets 的取舍）。

用法：
  python scripts/bot_perf_publish.py comment [--out-dir reports/perf]
  python scripts/bot_perf_publish.py publish [--out-dir reports/perf] [--branch r1]
  python scripts/bot_perf_publish.py --self-test
"""

from __future__ import annotations

import argparse
import base64
import datetime as dt
import hashlib
import json
import os
import sys
import tempfile
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

MARKER = "<!-- QEXED_PERF_REPORT -->"
BOT_NAME = "github-actions[bot]"
BOT_EMAIL = "41898282+github-actions[bot]@users.noreply.github.com"
SKIP_PERF_TAG = "[skip-perf]"
DEFAULT_BRANCH = "r1"
DEFAULT_OUT_DIR = "reports/perf"
DOCS_DIR = "docs/perf"
ARTIFACT_NAME = "qexed-perf-report"

# (产物文件名, 仓库内目标路径)
PUBLISH_FILES = (
    ("report.md", f"{DOCS_DIR}/report.md"),
    ("report.json", f"{DOCS_DIR}/report.json"),
    ("flamegraph.svg", f"{DOCS_DIR}/flamegraph.svg"),
)

COMMENT_MAX_CHARS = 60000
MD_EXCERPT_MAX_CHARS = 16000
API_TIMEOUT_SEC = 45

NO_TOKEN_MESSAGE = "缺少内置 GITHUB_TOKEN，Bot 步骤已跳过（未执行）"

LIMITATION_FALLBACK = (
    "火焰图为跨平台用户态轻量采样，不是 perf / eBPF / DTrace，不含内核栈与硬件性能计数器；"
    "极短负载样本量有限，无样本时不生成火焰图。CI runner 硬件与本机及运行中的 5 服不同，"
    "本报告不可冒充本机基准。"
)


class BotError(Exception):
    """GitHub API / 参数错误（消息中已脱敏）。"""


class GitHubAPIError(BotError):
    def __init__(self, status: int, method: str, path: str, detail: str) -> None:
        self.status = status
        super().__init__(f"GitHub API {method} {path} 返回 HTTP {status}: {detail}")


# ---------------------------------------------------------------------------
# 基础工具
# ---------------------------------------------------------------------------


def utc_now_iso() -> str:
    return dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def sha1_blob(data: bytes) -> str:
    """Git blob SHA1（等价于 git hash-object --stdin）。"""
    header = f"blob {len(data)}\0".encode("ascii")
    return hashlib.sha1(header + data).hexdigest()


def fmt_num(value: Any, digits: int = 3) -> str:
    if isinstance(value, bool) or value is None:
        return "—"
    try:
        return f"{float(value):.{digits}f}"
    except (TypeError, ValueError):
        return "—"


def fmt_int(value: Any) -> str:
    if isinstance(value, bool) or value is None:
        return "—"
    try:
        return str(int(value))
    except (TypeError, ValueError):
        return "—"


def md_escape(text: Any) -> str:
    return str(text).replace("|", "\\|").replace("\n", " ").replace("\r", " ")


def read_json(path: Path) -> dict[str, Any]:
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError) as exc:
        raise BotError(f"无法读取报告 JSON `{path}`: {exc}") from None
    if not isinstance(data, dict):
        raise BotError(f"报告 JSON `{path}` 顶层必须为对象")
    return data


def read_text(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8-sig")
    except OSError as exc:
        raise BotError(f"无法读取报告文件 `{path}`: {exc}") from None


def append_step_summary(text: str) -> None:
    summary_path = os.environ.get("GITHUB_STEP_SUMMARY")
    if not summary_path:
        return
    try:
        with open(summary_path, "a", encoding="utf-8") as handle:
            handle.write(text.rstrip() + "\n")
    except OSError as exc:
        print(f"::warning::写入 Step Summary 失败: {exc}")


def missing_token_summary(action: str) -> str:
    return (
        "## 性能报告 Bot 步骤已跳过（未执行）\n\n"
        f"- 动作：`{action}`\n"
        f"- 原因：{NO_TOKEN_MESSAGE}（GitHub Actions 会自动向 job 注入内置 `GITHUB_TOKEN`；"
        "若 job 权限不足请检查 workflow 的 `permissions`）。\n"
        "- 本步骤未伪造成功，未发布评论，未写入仓库文件。\n"
    )


def _redact_secrets(text: str, secrets: list[str]) -> str:
    cleaned = text
    for secret in sorted({s for s in secrets if s and len(s) >= 8}, key=len, reverse=True):
        cleaned = cleaned.replace(secret, "***REDACTED***")
    return cleaned


# ---------------------------------------------------------------------------
# GitHub REST API 客户端（仅内置 GITHUB_TOKEN）
# ---------------------------------------------------------------------------


class BotClient:
    def __init__(self, token: str, api_url: str) -> None:
        self._token = token
        self.api_url = api_url.rstrip("/")
        self._secrets = [token]

    @classmethod
    def from_env(cls) -> "BotClient | None":
        token = os.environ.get("GITHUB_TOKEN", "").strip()
        if not token:
            return None
        return cls(
            token=token,
            api_url=os.environ.get("GITHUB_API_URL", "https://api.github.com").strip(),
        )

    def request(self, method: str, path: str, payload: dict[str, Any] | None = None) -> Any:
        data = (
            json.dumps(payload, ensure_ascii=False).encode("utf-8")
            if payload is not None
            else None
        )
        headers = {
            "Accept": "application/vnd.github+json",
            "Authorization": f"Bearer {self._token}",
            "X-GitHub-Api-Version": "2022-11-28",
            "User-Agent": "qexed-perf-bot",
            "Content-Type": "application/json",
        }
        req = urllib.request.Request(
            f"{self.api_url}{path}", data=data, headers=headers, method=method
        )
        try:
            with urllib.request.urlopen(req, timeout=API_TIMEOUT_SEC) as resp:
                raw = resp.read()
        except urllib.error.HTTPError as exc:
            detail = _redact_secrets(
                exc.read().decode("utf-8", errors="replace")[:600], self._secrets
            )
            raise GitHubAPIError(exc.code, method, path, detail) from None
        except urllib.error.URLError as exc:
            raise BotError(
                f"GitHub API 网络错误 {method} {path}: "
                + _redact_secrets(str(exc.reason), self._secrets)
            ) from None
        if not raw:
            return {}
        try:
            return json.loads(raw.decode("utf-8"))
        except ValueError:
            raise BotError(f"GitHub API {method} {path} 返回非 JSON 响应") from None


# ---------------------------------------------------------------------------
# PR 评论渲染
# ---------------------------------------------------------------------------


def scale_summary(entry: dict[str, Any]) -> str:
    scale = entry.get("input_scale") or {}
    if not isinstance(scale, dict):
        scale = {}
    parts: list[str] = []
    key_labels = (
        ("players", "玩家"),
        ("chunks", "区块"),
        ("view_radius", "视距"),
        ("edits", "编辑"),
        ("ticks", "tick"),
        ("entities", "实体"),
        ("elements", "元素"),
        ("iterations", "迭代"),
        ("workers", "并发"),
        ("generated_chunks", "生成区块"),
        ("prewarmed_chunks", "预热区块"),
        ("rpc_calls", "RPC"),
        ("bytes", "字节"),
        ("frames", "帧"),
    )
    for key, label in key_labels:
        if scale.get(key) is not None:
            parts.append(f"{label}={fmt_int(scale.get(key))}")
    extra = scale.get("extra")
    if isinstance(extra, dict):
        for key, value in list(extra.items())[:4]:
            parts.append(f"{md_escape(key)}={md_escape(value)}")
    return ", ".join(parts) if parts else "—"


def render_comment(
    report: dict[str, Any],
    report_md: str,
    context: dict[str, str] | None = None,
) -> str:
    """渲染单条 PR 评论（含唯一标记，便于后续 PATCH 更新而不刷屏）。"""
    ctx = context or {}
    env = report.get("environment") or {}
    summary = report.get("summary") or {}
    profiler = report.get("profiler") or {}
    scenarios = report.get("scenarios") or []
    if not isinstance(env, dict):
        env = {}
    if not isinstance(summary, dict):
        summary = {}
    if not isinstance(profiler, dict):
        profiler = {}
    if not isinstance(scenarios, list):
        scenarios = []

    date = ctx.get("date") or report.get("generated_at") or utc_now_iso()
    repo = ctx.get("repository", "")
    run_id = ctx.get("source_run_id", "")
    server_url = ctx.get("server_url", "https://github.com").rstrip("/")
    run_url = ctx.get("source_run_url") or (
        f"{server_url}/{repo}/actions/runs/{run_id}" if repo and run_id else ""
    )
    artifacts_url = f"{run_url}#artifacts" if run_url else ""
    sha = ctx.get("pr_head_sha", "")

    cpu = env.get("cpu_model") or "未知 CPU"
    cores = fmt_int(env.get("logical_cores"))
    affinity = fmt_int(env.get("affinity_logical_cores"))
    arch = env.get("cpu_arch") or "—"
    os_name = env.get("os") or "—"
    os_version = env.get("os_version")
    os_text = f"{os_name} {os_version}" if os_version else os_name
    total_mem = fmt_num(env.get("total_memory_gb"), 2)
    rss = fmt_num(env.get("process_rss_gb"), 2)
    profile = env.get("profile") or "—"

    lines: list[str] = [
        MARKER,
        "## Qexed 性能报告（PR 评论 · CI runner 实测）",
        "",
        f"- 日期（UTC）：`{date}`",
        "- 运行："
        + (f"[Actions #{run_id}]({run_url})" if run_url else "—")
        + (f" · PR head `{sha[:12]}`" if sha else ""),
        f"- CI runner 硬件：{cpu} · {cores} 逻辑核（亲和 {affinity}）· `{arch}` · {os_text} · 总内存 {total_mem} GB · 进程 RSS {rss} GB · profile `{profile}`",
        f"- 场景：{fmt_int(summary.get('scenario_count'))} 个（通过 {fmt_int(summary.get('passed'))} / 未通过 {fmt_int(summary.get('failed'))}）· 最差 p99 {fmt_num(summary.get('worst_p99_ms'))} ms · 最低估算 TPS {fmt_num(summary.get('min_tps'), 2)}",
        "",
        "### 场景规模与 p99 / 门禁",
        "",
        "| 场景 | 输入规模 | avg ms | p99 ms | p99 门禁 ms | 写放大 | 上限 | 通过 |",
        "|---|---|---:|---:|---:|---:|---:|:---:|",
    ]
    for entry in scenarios:
        if not isinstance(entry, dict):
            continue
        latency = entry.get("latency_ms") or {}
        throughput = entry.get("throughput") or {}
        gate = entry.get("gate") or {}
        lines.append(
            "| {} | {} | {} | {} | {} | {} | {} | **{}** |".format(
                md_escape(entry.get("scenario", "—")),
                scale_summary(entry),
                fmt_num(latency.get("avg"), 3),
                fmt_num(latency.get("p99"), 3),
                fmt_num(gate.get("strict_limit_ms"), 2),
                fmt_num(throughput.get("write_amplification"), 2),
                fmt_num(gate.get("write_amplification_limit"), 2),
                "PASS" if gate.get("pass") else "FAIL",
            )
        )

    backend = profiler.get("backend") or "未知后端"
    sample_hz = fmt_int(profiler.get("sample_hz"))
    samples = fmt_int(profiler.get("samples_collected"))
    elapsed = fmt_int(profiler.get("elapsed_ms"))
    limitations = profiler.get("limitations")
    if not isinstance(limitations, list):
        limitations = []

    lines.extend(
        [
            "",
            "### 采样精度与限制",
            "",
            f"- 调用栈后端：`{backend}` · {samples} samples @ {sample_hz} Hz · {elapsed} ms · symbolication `{profiler.get('symbolication') or '—'}`",
            f"- {LIMITATION_FALLBACK}",
        ]
    )
    for item in limitations[:8]:
        lines.append(f"- {md_escape(item)}")

    files = profiler.get("files") or {}
    svg_name = files.get("svg") if isinstance(files, dict) else None
    svg_note = (
        f"火焰图文件 `{svg_name}` 已随 Artifact 上传，可在运行页 Artifacts 中查看。"
        if svg_name
        else "本次无有效 CPU 样本，未生成火焰图文件。"
    )
    lines.extend(
        [
            "",
            "### 火焰图 / 完整报告",
            "",
            f"- Artifact：`{ARTIFACT_NAME}`"
            + (f" · [下载/查看]({artifacts_url})" if artifacts_url else "")
            + (f" · `gh run download {run_id} -n {ARTIFACT_NAME}`" if run_id else ""),
            f"- {svg_note}",
            "- 完整报告（含硬件表、延迟分位表、Top Folded Stacks）见下方折叠区与 Artifact 中的 `report.md` / `report.html` / `report.json`。",
        ]
    )

    excerpt = report_md.strip()
    if excerpt:
        truncated = len(excerpt) > MD_EXCERPT_MAX_CHARS
        if truncated:
            excerpt = excerpt[:MD_EXCERPT_MAX_CHARS] + "\n\n…（完整内容见 Artifact / `docs/perf/report.md`）"
        lines.extend(
            [
                "",
                "<details><summary>完整 report.md（由 CI 采集生成）</summary>",
                "",
                excerpt,
                "",
                "</details>",
            ]
        )

    body = "\n".join(lines).rstrip() + "\n"
    if len(body) > COMMENT_MAX_CHARS:
        body = body[:COMMENT_MAX_CHARS] + "\n\n…（评论超长已截断，完整报告见 Artifact）\n"
    return body


# ---------------------------------------------------------------------------
# Git Data API 直接提交（不创建 PR）
# ---------------------------------------------------------------------------


def bot_identity() -> dict[str, str]:
    return {"name": BOT_NAME, "email": BOT_EMAIL}


def commit_message(report: dict[str, Any], context: dict[str, str]) -> str:
    summary = report.get("summary") or {}
    files = [dest for _src, dest in PUBLISH_FILES]
    lines = [
        f"perf(report): 更新 CI 性能报告与火焰图 {SKIP_PERF_TAG}",
        "",
        f"- 生成时间（UTC）：{report.get('generated_at') or utc_now_iso()}",
        f"- 来源：{context.get('source_run_url') or 'CI'}",
        f"- 场景：{fmt_int(summary.get('scenario_count'))}（通过 {fmt_int(summary.get('passed'))} / 未通过 {fmt_int(summary.get('failed'))}）· 最差 p99 {fmt_num(summary.get('worst_p99_ms'))} ms",
        f"- 目标路径：{', '.join(files)}",
        "- CI runner 硬件与本机/5 服不同；火焰图为跨平台用户态轻量采样，非 perf/eBPF/DTrace",
    ]
    return "\n".join(lines) + "\n"


def plan_doc_updates(
    out_dir: Path, existing_shas: dict[str, str]
) -> tuple[list[dict[str, Any]], list[str], list[str]]:
    """计算 docs/perf/ 需要写入的 blob；返回 (变更列表, 幂等跳过路径, 说明)。"""
    updates: list[dict[str, Any]] = []
    unchanged: list[str] = []
    notes: list[str] = []

    files_to_publish: list[tuple[str, str, bytes]] = []
    for src_name, dest_path in PUBLISH_FILES:
        path = out_dir / src_name
        if not path.is_file():
            if src_name == "flamegraph.svg":
                notes.append(
                    "本次无有效 CPU 样本，未生成/写入 `docs/perf/flamegraph.svg`（仓库既有文件保持不变）。"
                )
                continue
            raise BotError(f"缺少必需报告产物 `{path}`")
        content = path.read_bytes()
        if not content.strip():
            if src_name == "flamegraph.svg":
                notes.append("`flamegraph.svg` 为空，未写入 `docs/perf/flamegraph.svg`。")
                continue
            raise BotError(f"报告产物 `{path}` 为空")
        files_to_publish.append((src_name, dest_path, content))

    for src_name, dest_path, content in files_to_publish:
        blob_sha = sha1_blob(content)
        if existing_shas.get(dest_path) == blob_sha:
            unchanged.append(dest_path)
            continue
        updates.append(
            {
                "src": src_name,
                "path": dest_path,
                "content": content,
                "sha": blob_sha,
            }
        )
    return updates, unchanged, notes


def _existing_blob_shas(
    client: BotClient, repo: str, branch: str, base_tree: str
) -> dict[str, str]:
    try:
        tree = client.request("GET", f"/repos/{repo}/git/trees/{base_tree}?recursive=1")
    except GitHubAPIError as exc:
        raise BotError(f"读取基线 tree 失败: {exc}") from None
    entries = tree.get("tree")
    if not isinstance(entries, list) or tree.get("truncated"):
        # 大仓库递归树可能被截断，退回逐个 path 查询
        result: dict[str, str] = {}
        for _src, dest in PUBLISH_FILES:
            try:
                item = client.request(
                    "GET",
                    f"/repos/{repo}/contents/{urllib.parse.quote(dest)}?ref={urllib.parse.quote(branch, safe='')}",
                )
                if isinstance(item, dict) and item.get("type") == "file":
                    result[dest] = item.get("sha", "")
            except GitHubAPIError as exc:
                if exc.status != 404:
                    raise
        return result
    return {
        entry["path"]: entry["sha"]
        for entry in entries
        if isinstance(entry, dict)
        and entry.get("type") == "blob"
        and isinstance(entry.get("path"), str)
        and isinstance(entry.get("sha"), str)
    }


def publish_direct_commit(
    client: BotClient,
    repo: str,
    branch: str,
    out_dir: Path,
    report: dict[str, Any],
    context: dict[str, str],
) -> dict[str, Any]:
    """通过 Git Data API 在 branch 上创建 commit 并移动 ref；不创建 PR。"""
    ref = client.request(
        "GET", f"/repos/{repo}/git/ref/heads/{urllib.parse.quote(branch, safe='')}"
    )
    base_commit = (ref.get("object") or {}).get("sha")
    if not isinstance(base_commit, str):
        raise BotError(f"无法解析分支 `{branch}` 的 HEAD commit")
    base_commit_obj = client.request("GET", f"/repos/{repo}/git/commits/{base_commit}")
    base_tree = (base_commit_obj.get("tree") or {}).get("sha")
    if not isinstance(base_tree, str):
        raise BotError("无法解析基线 tree SHA")

    existing_shas = _existing_blob_shas(client, repo, branch, base_tree)
    updates, unchanged, notes = plan_doc_updates(out_dir, existing_shas)
    if not updates:
        return {
            "status": "skipped",
            "unchanged": unchanged,
            "notes": notes,
            "commit_sha": None,
        }

    tree_entries = []
    for item in updates:
        blob = client.request(
            "POST",
            f"/repos/{repo}/git/blobs",
            {
                "content": base64.b64encode(item["content"]).decode("ascii"),
                "encoding": "base64",
            },
        )
        blob_sha = blob.get("sha")
        if blob_sha != item["sha"]:
            raise BotError(f"blob SHA 校验不一致: `{item['path']}`")
        tree_entries.append(
            {"path": item["path"], "mode": "100644", "type": "blob", "sha": blob_sha}
        )

    new_tree = client.request(
        "POST",
        f"/repos/{repo}/git/trees",
        {"base_tree": base_tree, "tree": tree_entries},
    )
    new_tree_sha = new_tree.get("sha")
    if not isinstance(new_tree_sha, str):
        raise BotError("创建 tree 失败")

    identity = bot_identity()
    new_commit = client.request(
        "POST",
        f"/repos/{repo}/git/commits",
        {
            "message": commit_message(report, context),
            "tree": new_tree_sha,
            "parents": [base_commit],
            "author": identity,
            "committer": identity,
        },
    )
    new_commit_sha = new_commit.get("sha")
    if not isinstance(new_commit_sha, str):
        raise BotError("创建 Bot commit 失败")

    client.request(
        "PATCH",
        f"/repos/{repo}/git/refs/heads/{urllib.parse.quote(branch, safe='')}",
        {"sha": new_commit_sha, "force": False},
    )
    return {
        "status": "committed",
        "commit_sha": new_commit_sha,
        "written": [item["path"] for item in updates],
        "unchanged": unchanged,
        "notes": notes,
    }


# ---------------------------------------------------------------------------
# 命令实现
# ---------------------------------------------------------------------------


def resolve_repo() -> str:
    repo = os.environ.get("GITHUB_REPOSITORY", "").strip()
    if not repo or "/" not in repo:
        raise BotError("缺少 GITHUB_REPOSITORY（应为 owner/repo）")
    return repo


def load_event() -> dict[str, Any]:
    event_path = os.environ.get("GITHUB_EVENT_PATH", "").strip()
    if event_path and Path(event_path).is_file():
        try:
            data = json.loads(Path(event_path).read_text(encoding="utf-8"))
            if isinstance(data, dict):
                return data
        except (OSError, ValueError):
            pass
    return {}


def resolve_pr_number(out_dir: Path, event: dict[str, Any]) -> int:
    """优先使用 Artifact 中的 pr_number.txt（兼容 fork PR 的 workflow_run）。"""
    meta = out_dir / "pr_number.txt"
    if meta.is_file():
        raw = meta.read_text(encoding="utf-8-sig").strip()
        if raw.isdigit():
            return int(raw)
        raise BotError(f"Artifact 元数据 `{meta}` 不是有效 PR 编号")
    workflow_run = event.get("workflow_run") or {}
    if isinstance(workflow_run, dict):
        prs = workflow_run.get("pull_requests")
        if isinstance(prs, list) and prs:
            num = (prs[0] or {}).get("number")
            if num is not None:
                return int(num)
    pr = event.get("pull_request") or {}
    if isinstance(pr, dict) and pr.get("number") is not None:
        return int(pr["number"])
    if event.get("number") is not None:
        return int(event["number"])
    raw_env = os.environ.get("PR_NUMBER", "").strip()
    if raw_env.isdigit():
        return int(raw_env)
    raise BotError("无法从 pr_number.txt / GITHUB_EVENT_PATH / PR_NUMBER 解析 PR 编号")


def build_context(out_dir: Path, event: dict[str, Any]) -> dict[str, str]:
    repo = os.environ.get("GITHUB_REPOSITORY", "").strip()
    server_url = os.environ.get("GITHUB_SERVER_URL", "https://github.com").strip()
    workflow_run = event.get("workflow_run")
    if isinstance(workflow_run, dict) and workflow_run.get("id") is not None:
        # workflow_run 中 GITHUB_RUN_ID 是评论工作流的 run，Artifact 属于触发它的 run
        source_run_id = str(workflow_run["id"])
        source_run_url = str(
            workflow_run.get("html_url")
            or f"{server_url}/{repo}/actions/runs/{source_run_id}"
        )
    else:
        source_run_id = os.environ.get("GITHUB_RUN_ID", "").strip()
        source_run_url = (
            f"{server_url}/{repo}/actions/runs/{source_run_id}"
            if repo and source_run_id
            else ""
        )
    sha_file = out_dir / "pr_head_sha.txt"
    pr_head_sha = sha_file.read_text(encoding="utf-8-sig").strip() if sha_file.is_file() else ""
    return {
        "repository": repo,
        "source_run_id": source_run_id,
        "source_run_url": source_run_url,
        "server_url": server_url,
        "pr_head_sha": pr_head_sha,
        "date": utc_now_iso(),
    }


def cmd_comment(args: argparse.Namespace) -> int:
    action = "PR 评论"
    client = BotClient.from_env()
    if client is None:
        print(f"::error::{NO_TOKEN_MESSAGE}（{action}）")
        append_step_summary(missing_token_summary(action))
        return 2

    out_dir = Path(args.out_dir)
    report = read_json(out_dir / "report.json")
    report_md = read_text(out_dir / "report.md")
    event = load_event()
    body = render_comment(report, report_md, build_context(out_dir, event))
    repo = resolve_repo()
    pr_number = args.pr_number or resolve_pr_number(out_dir, event)

    existing_id: int | None = None
    page = 1
    while page <= 5:
        comments = client.request(
            "GET",
            f"/repos/{repo}/issues/{pr_number}/comments?per_page=100&page={page}",
        )
        if not isinstance(comments, list):
            break
        for comment in comments:
            if not isinstance(comment, dict):
                continue
            text = comment.get("body") or ""
            user = comment.get("user") or {}
            if MARKER in text and user.get("login") == BOT_NAME:
                existing_id = int(comment["id"])
                break
        if existing_id is not None or len(comments) < 100:
            break
        page += 1

    if existing_id is not None:
        client.request(
            "PATCH", f"/repos/{repo}/issues/comments/{existing_id}", {"body": body}
        )
        mode = f"更新已有 Bot 评论 #{existing_id}"
    else:
        client.request(
            "POST", f"/repos/{repo}/issues/{pr_number}/comments", {"body": body}
        )
        mode = "新建 Bot 评论"

    summary = report.get("summary") or {}
    append_step_summary(
        "## Qexed 性能报告 · PR 评论\n\n"
        f"- 已由 `{BOT_NAME}` {mode}（PR #{pr_number}，不修改仓库文件）\n"
        f"- 场景 {fmt_int(summary.get('scenario_count'))} 个，通过 {fmt_int(summary.get('passed'))} / 未通过 {fmt_int(summary.get('failed'))}，"
        f"最差 p99 {fmt_num(summary.get('worst_p99_ms'))} ms\n"
        "- CI runner 硬件与本机及运行中的 5 服不同；采样为跨平台用户态轻量采样，非 perf/eBPF/DTrace。\n"
    )
    print(f"OK: {mode}，PR #{pr_number}（{BOT_NAME}）")
    return 0


def cmd_publish(args: argparse.Namespace) -> int:
    action = "合并后 Bot 直提"
    client = BotClient.from_env()
    if client is None:
        print(f"::error::{NO_TOKEN_MESSAGE}（{action}）")
        append_step_summary(missing_token_summary(action))
        return 2

    out_dir = Path(args.out_dir)
    report = read_json(out_dir / "report.json")
    report_md = read_text(out_dir / "report.md")
    if not report_md.strip():
        raise BotError("report.md 为空，拒绝提交")
    repo = resolve_repo()
    branch = args.branch
    context = build_context(out_dir, load_event())
    result = publish_direct_commit(client, repo, branch, out_dir, report, context)

    if result["status"] == "skipped":
        append_step_summary(
            "## Qexed 性能报告 · Bot 直提（幂等跳过）\n\n"
            f"- `{BOT_NAME}` 检查 `docs/perf/` 后目标 blob SHA 与 `{branch}` 现有内容一致，未创建新 commit。\n"
        )
        print(f"OK: 幂等跳过，docs/perf/ 已是最新（{branch}）")
        return 0

    notes = "\n".join(f"- {note}" for note in result["notes"])
    append_step_summary(
        "## Qexed 性能报告 · Bot 直提\n\n"
        f"- 已由 `{BOT_NAME}` 直接提交 `{result['commit_sha']}` 到 `{branch}`（未创建 PR，未修改 readme.md）\n"
        f"- 写入：{', '.join(result['written'])}\n"
        + (f"- 说明：\n{notes}\n" if notes else "")
        + "- CI runner 硬件与本机及运行中的 5 服不同；采样为跨平台用户态轻量采样，非 perf/eBPF/DTrace。\n"
    )
    print(
        f"OK: {BOT_NAME} 直接提交 {result['commit_sha']} 到 {branch}（{', '.join(result['written'])}，未创建 PR）"
    )
    return 0


# ---------------------------------------------------------------------------
# 自测（不调用 GitHub API、不读取任何密钥）
# ---------------------------------------------------------------------------


def self_test() -> int:
    checks = 0

    def check(condition: bool, label: str) -> None:
        nonlocal checks
        if not condition:
            raise AssertionError(f"SELF-TEST FAILED: {label}")
        checks += 1

    with tempfile.TemporaryDirectory(prefix="qexed-perf-selftest-") as tmp:
        out_dir = Path(tmp)
        report = {
            "schema_version": "1.0",
            "generated_at": "2026-01-01T00:00:00Z",
            "environment": {
                "logical_cores": 4,
                "affinity_logical_cores": 4,
                "cpu_model": "Test Runner CPU",
                "cpu_arch": "x86_64",
                "os": "linux",
                "os_version": "Ubuntu 24.04",
                "total_memory_gb": 16.0,
                "process_rss_gb": 1.25,
                "profile": "release",
                "memory_source": "/proc/meminfo",
            },
            "summary": {
                "scenario_count": 2,
                "passed": 1,
                "failed": 1,
                "worst_p99_ms": 12.5,
                "min_tps": 20.0,
            },
            "sources": ["reports/perf/bench_scenarios.jsonl"],
            "gate_reference": ["p99 <= 10ms"],
            "profiler": {
                "backend": "ITIMER_PROF+SIGPROF",
                "sample_hz": 99,
                "samples_collected": 42,
                "elapsed_ms": 420,
                "symbolication": "named",
                "limitations": ["用户态轻量采样，非 perf/eBPF/DTrace"],
                "files": {"svg": "flamegraph.svg", "folded": "flamegraph.folded"},
            },
            "scenarios": [
                {
                    "scenario": "chunk-encode",
                    "source": "bench",
                    "input_scale": {"chunks": 64, "view_radius": 8, "extra": {"seed": 42}},
                    "latency_ms": {"avg": 1.2, "p99": 1.5},
                    "throughput": {"tps": 20.0, "write_amplification": 1.1},
                    "gate": {"strict_limit_ms": 2.0, "write_amplification_limit": 2.0, "pass": True},
                },
                {
                    "scenario": "play-tick",
                    "source": "bench",
                    "input_scale": {"players": 8, "ticks": 200},
                    "latency_ms": {"avg": 3.0, "p99": 12.5},
                    "throughput": {"tps": 20.0, "write_amplification": 1.5},
                    "gate": {"strict_limit_ms": 10.0, "write_amplification_limit": 2.0, "pass": False},
                },
            ],
        }
        report_md = "# Qexed 性能报告\n\n| 场景 | p99 ms |\n|---|---:|\n| play-tick | 12.5 |\n"
        svg = '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"></svg>\n'
        (out_dir / "report.json").write_text(json.dumps(report, ensure_ascii=False), encoding="utf-8")
        (out_dir / "report.md").write_text(report_md, encoding="utf-8")
        (out_dir / "flamegraph.svg").write_text(svg, encoding="utf-8")
        (out_dir / "pr_number.txt").write_text("77\n", encoding="utf-8")
        (out_dir / "pr_head_sha.txt").write_text("abcdef1234567890\n", encoding="utf-8")

        check(resolve_pr_number(out_dir, {}) == 77, "从 Artifact pr_number.txt 解析 PR 编号")
        context = {
            "repository": "qexed/qexed_r1",
            "source_run_id": "123456",
            "source_run_url": "https://github.com/qexed/qexed_r1/actions/runs/123456",
            "server_url": "https://github.com",
            "pr_head_sha": "abcdef1234567890",
            "date": "2026-01-01T00:00:00Z",
        }
        body = render_comment(report, report_md, context)
        check(body.count(MARKER) == 1, "评论包含唯一标记")
        check("2026-01-01T00:00:00Z" in body, "评论包含日期")
        check("Test Runner CPU" in body and "4 逻辑核" in body and "16.00 GB" in body, "评论包含硬件/核心/内存")
        check("chunk-encode" in body and "play-tick" in body and "12.500" in body, "评论包含场景与 p99")
        check("10.00" in body and "PASS" in body and "FAIL" in body, "评论包含门禁表格")
        check("非 perf/eBPF/DTrace" in body and "CI runner 硬件与本机" in body, "评论包含采样精度限制说明")
        check("qexed-perf-report" in body and "actions/runs/123456" in body, "评论包含 Artifact/运行链接")
        check("完整 report.md" in body, "评论包含 report.md 内容")
        check("abcdef123456" in body, "评论包含 PR head SHA")
        check(len(body) < COMMENT_MAX_CHARS, "评论长度未超限")

        updated = render_comment(report, report_md + "\n新增行\n", context)
        check(updated.count(MARKER) == 1, "更新评论仍仅有一个标记")

        existing: dict[str, str] = {}
        updates, unchanged, notes = plan_doc_updates(out_dir, existing)
        check(len(updates) == 3 and not unchanged, "首次发布包含 3 个目标文件")
        check([u["path"] for u in updates] == [dest for _s, dest in PUBLISH_FILES], "目标路径正确")
        check(sha1_blob(b"hello world") == "95d09f2b10159347eece71399a7e2e907ea3df4f", "blob SHA 与 git 一致")
        check(not notes, "有 SVG 时无缺样本说明")

        shas = {u["path"]: u["sha"] for u in updates}
        updates2, unchanged2, _notes2 = plan_doc_updates(out_dir, shas)
        check(not updates2 and len(unchanged2) == 3, "相同内容幂等跳过提交")

        (out_dir / "report.md").write_text(report_md + "\nchange\n", encoding="utf-8")
        updates3, unchanged3, _notes3 = plan_doc_updates(out_dir, shas)
        check(len(updates3) == 1 and updates3[0]["path"] == "docs/perf/report.md", "仅变更文件进入 tree")
        check(len(unchanged3) == 2, "未变更文件保持幂等")

        (out_dir / "flamegraph.svg").unlink()
        updates4, _unchanged4, notes4 = plan_doc_updates(out_dir, shas)
        check(
            [u["path"] for u in updates4] == ["docs/perf/report.md"]
            and "docs/perf/flamegraph.svg" not in [u["path"] for u in updates4],
            "无 SVG 时不写入 SVG",
        )
        check(any("无有效 CPU 样本" in n for n in notes4), "无 SVG 时给出说明")

        msg = commit_message(report, context)
        check(SKIP_PERF_TAG in msg, "commit message 含 [skip-perf] 防循环")
        ident = bot_identity()
        check(
            ident == {"name": BOT_NAME, "email": BOT_EMAIL},
            "author/committer 为 github-actions[bot]",
        )
        check("GITHUB_TOKEN" in missing_token_summary("PR 评论"), "缺 token 摘要有明确说明")
        check("自定义 Secret" not in missing_token_summary("PR 评论"), "无自定义 Secret 引用")

    print(f"SELF-TEST PASSED ({checks} checks, 无 GitHub API 调用、无密钥读取)")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Qexed 性能报告 Bot 发布工具（零 Secrets）")
    parser.add_argument("--self-test", action="store_true", help="运行本地自测（不联网）")
    sub = parser.add_subparsers(dest="command")
    for name, help_text in (
        ("comment", "在 PR 评论区发布/更新性能报告"),
        ("publish", "通过 Git Data API 直接提交 docs/perf/* 到指定分支（不创建 PR）"),
    ):
        p = sub.add_parser(name, help=help_text)
        p.add_argument("--out-dir", default=DEFAULT_OUT_DIR, help="报告产物目录（默认 reports/perf）")
        if name == "comment":
            p.add_argument("--pr-number", type=int, default=None, help="PR 编号（默认从 pr_number.txt 读取）")
        else:
            p.add_argument("--branch", default=DEFAULT_BRANCH, help="目标分支（默认 r1）")
    return parser


def main() -> int:
    parser = build_parser()
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if args.command == "comment":
        return cmd_comment(args)
    if args.command == "publish":
        return cmd_publish(args)
    parser.print_help()
    return 1


if __name__ == "__main__":
    try:
        sys.exit(main())
    except BotError as exc:
        print(f"::error::Bot 发布失败: {exc}")
        sys.exit(2)
    except Exception as exc:  # noqa: BLE001
        print(f"::error::Bot 发布异常: {type(exc).__name__}: {exc}")
        sys.exit(2)
