//! 相邻跳注册表 + BFS 组链 + 双向转译入口。

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

use qexed_packet_id_table::all_protocols;

use crate::context::{LossBehavior, TranslationContext};
use crate::error::TranslateError;
use crate::packet::TranslatedPacket;
use crate::step::{IdentityStep, ProtocolStep, StepRegistry};

/// 相邻跳集合与组链器。
///
/// 跳按 `from_version` 索引；`find_path` 在该有向图上做 BFS。
/// 默认链由全部 54 个受支持协议按顺序注册 [`IdentityStep`] 组成，
/// 因此任何受支持协议都能组出到 779 的链；真实改写跳后续按段覆盖即可。
pub struct TranslationChain {
    steps: Vec<Arc<dyn ProtocolStep>>,
    index: HashMap<i32, Vec<usize>>,
}

impl Default for TranslationChain {
    fn default() -> Self {
        Self::new()
    }
}

impl TranslationChain {
    pub fn new() -> Self {
        Self {
            steps: Vec::new(),
            index: HashMap::new(),
        }
    }

    pub fn builder() -> ChainBuilder {
        ChainBuilder::new()
    }

    /// 构造已注册默认相邻直通跳的链（54 协议 → 53 跳）。
    pub fn with_default_identity_chain() -> Self {
        Self::builder().with_default_identity_chain().build()
    }

    /// 注册一个跳（take ownership）。
    pub fn register<S: ProtocolStep + 'static>(&mut self, step: S) {
        self.register_shared(Arc::new(step));
    }

    /// 注册一个共享跳，便于多个链复用同一跳实例。
    pub fn register_shared(&mut self, step: Arc<dyn ProtocolStep>) {
        let from = step.from_version();
        self.index.entry(from).or_default().push(self.steps.len());
        self.steps.push(step);
    }

    /// 替换 `(from, to)` 段上已注册的跳（例如用真实 `ProtocolStep` 覆盖默认 `IdentityStep`）。
    ///
    /// 移除所有匹配的旧跳后重建索引，再注册新跳，不依赖 BFS 注册顺序。
    pub fn replace_step<S: ProtocolStep + 'static>(&mut self, from: i32, to: i32, step: S) {
        self.replace_step_shared(from, to, Arc::new(step));
    }

    /// 以共享句柄替换 `(from, to)` 段上的跳，供插件复用已构建的 `Arc<dyn ProtocolStep>`。
    pub fn replace_step_shared(&mut self, from: i32, to: i32, step: Arc<dyn ProtocolStep>) {
        self.steps
            .retain(|s| s.from_version() != from || s.to_version() != to);
        self.index.clear();
        for (i, s) in self.steps.iter().enumerate() {
            self.index.entry(s.from_version()).or_default().push(i);
        }
        self.register_shared(step);
    }

    /// 已注册跳数量。
    pub fn step_count(&self) -> usize {
        self.steps.len()
    }

    /// 从某个版本出发的所有相邻跳，供观测。
    pub fn steps_from(&self, version: i32) -> Vec<&dyn ProtocolStep> {
        self.index
            .get(&version)
            .map(|ids| ids.iter().map(|&i| self.steps[i].as_ref()).collect())
            .unwrap_or_default()
    }

    /// 在有向相邻版本图上 BFS 求 `from -> to` 的跳序列。
    ///
    /// `from == to` 时返回空路径（无需转译）；不可达返回 [`TranslateError::NoPath`]。
    pub fn find_path(&self, from: i32, to: i32) -> Result<Vec<&dyn ProtocolStep>, TranslateError> {
        if from == to {
            return Ok(Vec::new());
        }

        let mut visited: HashSet<i32> = HashSet::new();
        let mut queue: VecDeque<i32> = VecDeque::new();
        // child -> (parent, 使用的跳索引)，用于回溯路径。
        let mut parent: HashMap<i32, (i32, usize)> = HashMap::new();

        visited.insert(from);
        queue.push_back(from);
        let mut reached = false;

        while let Some(version) = queue.pop_front() {
            let Some(step_ids) = self.index.get(&version) else {
                continue;
            };
            for &step_id in step_ids {
                let next = self.steps[step_id].to_version();
                if !visited.insert(next) {
                    continue;
                }
                parent.insert(next, (version, step_id));
                if next == to {
                    reached = true;
                    break;
                }
                queue.push_back(next);
            }
            if reached {
                break;
            }
        }

        if !reached {
            return Err(TranslateError::NoPath { from, to });
        }

        let mut reversed: Vec<usize> = Vec::new();
        let mut cursor = to;
        while cursor != from {
            let (prev, step_id) = parent[&cursor];
            reversed.push(step_id);
            cursor = prev;
        }
        reversed.reverse();
        Ok(reversed
            .into_iter()
            .map(|step_id| self.steps[step_id].as_ref())
            .collect())
    }

    /// 出站方向（Minecraft Clientbound = 服务端 → 客户端）：`779 -> 客户端协议 v` 降级。
    ///
    /// 默认图只有 `v -> v+1` 正向边，因此必须复用 `find_path(v, 779).rev()` 反序
    /// 应用各跳的 `translate_clientbound`（不能对 `find_path(779, v)` 求路）。
    pub fn translate_clientbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        Self::apply_loss_policy(ctx, packet)?;
        if packet.skipped {
            return Ok(());
        }
        let path = self.find_path(ctx.client_protocol, ctx.target_protocol)?;
        for step in path.into_iter().rev() {
            if packet.skipped {
                return Ok(());
            }
            step.translate_clientbound(packet, ctx)?;
        }
        if !packet.skipped {
            ctx.stats.record_translated();
        }
        Ok(())
    }

    /// 入站方向（Minecraft Serverbound = 客户端 → 服务端）：`客户端协议 v -> 779` 升级。
    ///
    /// 沿 `find_path(v, 779)` 正序应用各跳的 `translate_serverbound`。
    pub fn translate_serverbound(
        &self,
        packet: &mut TranslatedPacket,
        ctx: &mut TranslationContext,
    ) -> Result<(), TranslateError> {
        Self::apply_loss_policy(ctx, packet)?;
        if packet.skipped {
            return Ok(());
        }
        let path = self.find_path(ctx.client_protocol, ctx.target_protocol)?;
        for step in path {
            if packet.skipped {
                return Ok(());
            }
            step.translate_serverbound(packet, ctx)?;
        }
        if !packet.skipped {
            ctx.stats.record_translated();
        }
        Ok(())
    }

    fn apply_loss_policy(
        ctx: &mut TranslationContext,
        packet: &mut TranslatedPacket,
    ) -> Result<(), TranslateError> {
        match ctx.loss_policy.behavior_for_packet(&packet.name) {
            LossBehavior::Reject => {
                ctx.stats.record_rejected();
                Err(TranslateError::RejectedByPolicy(packet.name.clone()))
            }
            LossBehavior::Approximate => {
                ctx.stats.record_approximated();
                Ok(())
            }
            LossBehavior::Drop => {
                packet.skip();
                ctx.stats.record_dropped();
                Ok(())
            }
            LossBehavior::KeepBestEffort => Ok(()),
        }
    }
}

impl StepRegistry for TranslationChain {
    fn register<S: ProtocolStep + 'static>(&mut self, step: S) {
        TranslationChain::register(self, step);
    }
}

/// [`TranslationChain`] 的流式构造器。
pub struct ChainBuilder {
    chain: TranslationChain,
}

impl Default for ChainBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl ChainBuilder {
    pub fn new() -> Self {
        Self {
            chain: TranslationChain::new(),
        }
    }

    pub fn step<S: ProtocolStep + 'static>(mut self, step: S) -> Self {
        self.chain.register(step);
        self
    }

    /// 基于 `ALL_PROTOCOLS` 自动注册相邻直通跳（每协议到下一个协议）。
    pub fn with_default_identity_chain(self) -> Self {
        self.with_default_identity_chain_excluding(&[])
    }

    /// 注册默认相邻直通跳，但跳过 `excluded` 中的 `(from, to)` 段，
    /// 供随后注册真实 `ProtocolStep` 覆盖（不依赖注册顺序）。
    pub fn with_default_identity_chain_excluding(mut self, excluded: &[(i32, i32)]) -> Self {
        for pair in all_protocols().windows(2) {
            let (from, to) = (pair[0] as i32, pair[1] as i32);
            if !excluded.contains(&(from, to)) {
                self.chain.register(IdentityStep::new(from, to));
            }
        }
        self
    }

    pub fn build(self) -> TranslationChain {
        self.chain
    }
}
