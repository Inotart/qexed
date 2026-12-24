//! 确定性命令缓冲：批量系统向阶段末提交命令，FIFO 应用（零分配稳态）。

use qexed_kernel::{BlockPos, RawId};

/// 内核级确定性命令（按入队顺序在阶段末应用）。
#[derive(Debug, Clone, PartialEq)]
pub enum CoreCommand {
    /// 设置方块状态。
    SetBlock { pos: BlockPos, state: u32 },
    /// 生成实体。
    SpawnEntity {
        type_raw_id: RawId,
        pos: [f64; 3],
    },
    /// 移除实体。
    RemoveEntity { entity_id: u64 },
    /// 造成伤害。
    Damage {
        entity_id: u64,
        amount: f32,
        source_raw_id: RawId,
    },
    /// 插件自定义命令（带插件命名空间名与不透明负载）。
    Custom {
        name: &'static str,
        payload: Vec<u8>,
    },
}

/// 确定性命令缓冲（FIFO，双缓冲支持重入 apply 且稳态复用容量）。
#[derive(Debug, Default, Clone)]
pub struct CommandBuffer {
    commands: Vec<CoreCommand>,
    spare: Vec<CoreCommand>,
}

impl CommandBuffer {
    /// 创建空缓冲。
    pub fn new() -> Self {
        Self::default()
    }

    /// 预分配容量（稳态复用避免扩容）。
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            commands: Vec::with_capacity(capacity),
            spare: Vec::with_capacity(capacity),
        }
    }

    /// 入队一条命令。
    pub fn push(&mut self, command: CoreCommand) {
        self.commands.push(command);
    }

    /// 批量入队。
    pub fn extend<I: IntoIterator<Item = CoreCommand>>(&mut self, commands: I) {
        self.commands.extend(commands);
    }

    /// 待应用命令数量。
    pub fn len(&self) -> usize {
        self.commands.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    /// 命令切片（只读观测）。
    pub fn as_slice(&self) -> &[CoreCommand] {
        &self.commands
    }

    /// 按 FIFO 顺序取出全部命令（保留已分配容量）。
    pub fn drain(&mut self) -> std::vec::Drain<'_, CoreCommand> {
        self.commands.drain(..)
    }

    /// 按 FIFO 顺序应用命令；回调可继续向缓冲入队（新命令在本轮之后按 FIFO 处理）。
    /// 双缓冲交替复用容量，稳态不重新分配。
    pub fn apply<F>(&mut self, mut apply: F) -> usize
    where
        F: FnMut(&mut CommandBuffer, CoreCommand),
    {
        let mut applied = 0;
        loop {
            std::mem::swap(&mut self.commands, &mut self.spare);
            if self.spare.is_empty() {
                std::mem::swap(&mut self.commands, &mut self.spare);
                break;
            }
            let mut current = std::mem::take(&mut self.spare);
            for command in current.drain(..) {
                apply(self, command);
                applied += 1;
            }
            current.clear();
            self.spare = current;
        }
        applied
    }

    /// 清空未应用命令。
    pub fn clear(&mut self) {
        self.commands.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fifo_order_and_capacity_reuse() {
        let mut buffer = CommandBuffer::with_capacity(4);
        let pos = BlockPos { x: 1, y: 2, z: 3 };
        buffer.push(CoreCommand::SetBlock { pos, state: 1 });
        buffer.push(CoreCommand::Damage {
            entity_id: 7,
            amount: 2.5,
            source_raw_id: RawId::new(1),
        });
        buffer.push(CoreCommand::Custom {
            name: "acme:test",
            payload: vec![1, 2],
        });
        assert_eq!(buffer.len(), 3);

        let mut seen = Vec::new();
        let applied = buffer.apply(|buffer, command| match command {
            CoreCommand::SetBlock { state, .. } => {
                seen.push(format!("block:{state}"));
                // 回调继续入队：将在本轮之后按 FIFO 处理。
                buffer.push(CoreCommand::Custom {
                    name: "acme:followup",
                    payload: Vec::new(),
                });
            }
            CoreCommand::Damage { entity_id, .. } => seen.push(format!("damage:{entity_id}")),
            CoreCommand::Custom { name, payload } => {
                seen.push(format!("custom:{name}:{}", payload.len()))
            }
            _ => seen.push("other".to_string()),
        });
        assert_eq!(applied, 4);
        assert_eq!(
            seen,
            vec!["block:1", "damage:7", "custom:acme:test:2", "custom:acme:followup:0"]
        );
        assert!(buffer.is_empty());
        // 容量保留，再次入队不改变长度语义。
        buffer.push(CoreCommand::RemoveEntity { entity_id: 1 });
        assert_eq!(buffer.len(), 1);
        assert_eq!(buffer.drain().count(), 1);

        // 连续多轮 apply（含回调重入）容量稳定。
        let capacity = buffer.commands.capacity();
        for _ in 0..16 {
            buffer.push(CoreCommand::SetBlock { pos, state: 1 });
            let applied = buffer.apply(|buffer, command| {
                if matches!(command, CoreCommand::SetBlock { .. }) {
                    buffer.push(CoreCommand::RemoveEntity { entity_id: 2 });
                }
            });
            assert_eq!(applied, 2);
            assert!(buffer.is_empty());
            assert_eq!(buffer.commands.capacity(), capacity);
            assert_eq!(buffer.spare.capacity(), capacity);
        }
    }
}
