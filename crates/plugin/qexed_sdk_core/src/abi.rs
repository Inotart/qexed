//! 版本化批量 ABI（v1）：小端固定布局 + header `{magic, abi_version, kind, count, stride}`。
//!
//! 供 T1 原生 / T2 WASM 插件零拷贝批量传递；T0 也可用于批量快照/回放与基准。
//! 记录布局均为固定字节宽度的手工小端编解码（不依赖 `unsafe` / `repr(C)` 填充差异）。
//!
//! header（16 字节）：
//! `magic[4] = "QBA1" | abi_version u16 | kind u16 | count u32 | stride u32`
//!
//! - 实体记录（96 字节，[`ENTITY_RECORD_SIZE`]）：见 [`EntityRecord`]；
//! - 方块记录（20 字节，[`BLOCK_RECORD_SIZE`]）：见 [`BlockRecord`]。

use qexed_kernel::{BlockPos, EntityState, RawId};

use crate::slot::BlockState;

/// 当前批量 ABI 版本。
pub const ABI_VERSION: u16 = 1;

/// header 固定字节数。
pub const HEADER_LEN: usize = 16;

/// 批量魔数。
pub const MAGIC: [u8; 4] = *b"QBA1";

/// 实体记录固定字节数。
pub const ENTITY_RECORD_SIZE: usize = 96;

/// 方块记录固定字节数。
pub const BLOCK_RECORD_SIZE: usize = 20;

/// 批量种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BatchKind {
    /// 实体状态批次（[`EntityRecord`]）。
    EntityStates,
    /// 方块状态批次（[`BlockRecord`]）。
    BlockStates,
    /// 其他/扩展种类。
    Other(u16),
}

impl BatchKind {
    /// 编码为 `u16`。
    pub const fn code(self) -> u16 {
        match self {
            BatchKind::EntityStates => 1,
            BatchKind::BlockStates => 2,
            BatchKind::Other(code) => code,
        }
    }

    /// 由 `u16` 解码。
    pub const fn from_code(code: u16) -> Self {
        match code {
            1 => BatchKind::EntityStates,
            2 => BatchKind::BlockStates,
            other => BatchKind::Other(other),
        }
    }
}

/// 批量 ABI 错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AbiError {
    /// 输入字节不足。
    #[error("batch too short: need at least {need} bytes, got {got}")]
    TooShort { need: usize, got: usize },
    /// 魔数不匹配。
    #[error("bad batch magic")]
    BadMagic,
    /// ABI 版本不受支持。
    #[error("unsupported batch abi version: {0}")]
    UnsupportedVersion(u16),
    /// 批次种类与期望不符。
    #[error("unexpected batch kind: expected {expected:?}, got {actual:?}")]
    UnexpectedKind {
        expected: BatchKind,
        actual: BatchKind,
    },
    /// 记录跨度与期望不符。
    #[error("batch stride mismatch: expected {expected}, got {actual}")]
    StrideMismatch { expected: u32, actual: u32 },
    /// 负载长度与 header 不符。
    #[error("batch payload length mismatch: expected {expected}, got {actual}")]
    PayloadLength { expected: usize, actual: usize },
    /// 批次过大导致长度溢出。
    #[error("batch size overflow")]
    SizeOverflow,
}

/// 批量 header。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BatchHeader {
    /// ABI 版本。
    pub abi_version: u16,
    /// 批次种类。
    pub kind: BatchKind,
    /// 记录数量。
    pub count: u32,
    /// 单条记录字节跨度。
    pub stride: u32,
}

impl BatchHeader {
    /// 构造 v1 header。
    pub fn new(kind: BatchKind, count: u32, stride: u32) -> Self {
        Self {
            abi_version: ABI_VERSION,
            kind,
            count,
            stride,
        }
    }

    /// 写入 header 到输出缓冲（追加 16 字节）。
    pub fn encode_into(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&MAGIC);
        out.extend_from_slice(&self.abi_version.to_le_bytes());
        out.extend_from_slice(&self.kind.code().to_le_bytes());
        out.extend_from_slice(&self.count.to_le_bytes());
        out.extend_from_slice(&self.stride.to_le_bytes());
    }

    /// 解析 header；校验魔数与 ABI 版本。
    pub fn parse(bytes: &[u8]) -> Result<Self, AbiError> {
        if bytes.len() < HEADER_LEN {
            return Err(AbiError::TooShort {
                need: HEADER_LEN,
                got: bytes.len(),
            });
        }
        if bytes[0..4] != MAGIC {
            return Err(AbiError::BadMagic);
        }
        let abi_version = u16::from_le_bytes([bytes[4], bytes[5]]);
        if abi_version != ABI_VERSION {
            return Err(AbiError::UnsupportedVersion(abi_version));
        }
        let kind = BatchKind::from_code(u16::from_le_bytes([bytes[6], bytes[7]]));
        let count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]);
        let stride = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
        Ok(Self {
            abi_version,
            kind,
            count,
            stride,
        })
    }
}

/// 解析 header 并校验负载长度；返回 header 与负载切片。
pub fn parse_batch(bytes: &[u8]) -> Result<(BatchHeader, &[u8]), AbiError> {
    let header = BatchHeader::parse(bytes)?;
    let payload = &bytes[HEADER_LEN..];
    let expected = (header.count as usize)
        .checked_mul(header.stride as usize)
        .ok_or(AbiError::SizeOverflow)?;
    if payload.len() != expected {
        return Err(AbiError::PayloadLength {
            expected,
            actual: payload.len(),
        });
    }
    Ok((header, payload))
}

/// 实体批量记录（96 字节固定布局，小端）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EntityRecord {
    /// 实体 id。
    pub entity_id: u64,
    /// 实体类型 RawId。
    pub type_raw_id: u32,
    /// 位标志：bit0 = alive。
    pub flags: u32,
    /// 位置。
    pub pos: [f64; 3],
    /// 速度（预留给物理/同步；[`EntityState`] 不承载）。
    pub vel: [f64; 3],
    /// 偏航角。
    pub yaw: f32,
    /// 俯仰角。
    pub pitch: f32,
    /// 生命值（预留）。
    pub health: f32,
    /// AI 状态（预留）。
    pub ai_state: u32,
    /// 目标实体 id（预留）。
    pub target: u64,
    /// 额外扩展字段（预留）。
    pub extra: u64,
}

const _: () = assert!(std::mem::size_of::<EntityRecord>() == 96);

impl EntityRecord {
    /// 记录字节数。
    pub const SIZE: usize = ENTITY_RECORD_SIZE;

    /// 由内核 [`EntityState`] 构造（预留字段取默认值）。
    pub fn from_state(state: &EntityState) -> Self {
        Self {
            entity_id: state.entity_id,
            type_raw_id: state.type_raw_id.as_u32(),
            flags: u32::from(state.alive),
            pos: state.pos,
            vel: [0.0; 3],
            yaw: state.yaw,
            pitch: state.pitch,
            health: 20.0,
            ai_state: 0,
            target: 0,
            extra: 0,
        }
    }

    /// 转为内核 [`EntityState`]。
    pub fn to_state(&self) -> EntityState {
        EntityState {
            entity_id: self.entity_id,
            type_raw_id: RawId::new(self.type_raw_id),
            pos: self.pos,
            yaw: self.yaw,
            pitch: self.pitch,
            alive: self.flags & 1 != 0,
        }
    }

    /// 写入 96 字节小端布局。
    pub fn encode_into(&self, out: &mut [u8]) {
        debug_assert!(out.len() >= Self::SIZE);
        out[0..8].copy_from_slice(&self.entity_id.to_le_bytes());
        out[8..12].copy_from_slice(&self.type_raw_id.to_le_bytes());
        out[12..16].copy_from_slice(&self.flags.to_le_bytes());
        for (index, value) in self.pos.iter().enumerate() {
            let offset = 16 + index * 8;
            out[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        }
        for (index, value) in self.vel.iter().enumerate() {
            let offset = 40 + index * 8;
            out[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
        }
        out[64..68].copy_from_slice(&self.yaw.to_le_bytes());
        out[68..72].copy_from_slice(&self.pitch.to_le_bytes());
        out[72..76].copy_from_slice(&self.health.to_le_bytes());
        out[76..80].copy_from_slice(&self.ai_state.to_le_bytes());
        out[80..88].copy_from_slice(&self.target.to_le_bytes());
        out[88..96].copy_from_slice(&self.extra.to_le_bytes());
    }

    /// 从至少 96 字节的小端布局解码。
    pub fn decode(bytes: &[u8]) -> Result<Self, AbiError> {
        if bytes.len() < Self::SIZE {
            return Err(AbiError::TooShort {
                need: Self::SIZE,
                got: bytes.len(),
            });
        }
        let read_u64 = |offset: usize| {
            let mut array = [0_u8; 8];
            array.copy_from_slice(&bytes[offset..offset + 8]);
            u64::from_le_bytes(array)
        };
        let read_u32 = |offset: usize| {
            let mut array = [0_u8; 4];
            array.copy_from_slice(&bytes[offset..offset + 4]);
            u32::from_le_bytes(array)
        };
        let read_f32 = |offset: usize| {
            let mut array = [0_u8; 4];
            array.copy_from_slice(&bytes[offset..offset + 4]);
            f32::from_le_bytes(array)
        };
        Ok(Self {
            entity_id: read_u64(0),
            type_raw_id: read_u32(8),
            flags: read_u32(12),
            pos: [
                f64::from_bits(read_u64(16)),
                f64::from_bits(read_u64(24)),
                f64::from_bits(read_u64(32)),
            ],
            vel: [
                f64::from_bits(read_u64(40)),
                f64::from_bits(read_u64(48)),
                f64::from_bits(read_u64(56)),
            ],
            yaw: read_f32(64),
            pitch: read_f32(68),
            health: read_f32(72),
            ai_state: read_u32(76),
            target: read_u64(80),
            extra: read_u64(88),
        })
    }
}

/// 方块批量记录（20 字节固定布局，小端）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockRecord {
    /// 坐标。
    pub pos: BlockPos,
    /// 状态数值。
    pub state: u32,
    /// 位标志：bit0 = active。
    pub flags: u32,
}

const _: () = assert!(std::mem::size_of::<BlockRecord>() == 20);

impl BlockRecord {
    /// 记录字节数。
    pub const SIZE: usize = BLOCK_RECORD_SIZE;

    /// 由 [`BlockState`] 构造。
    pub fn from_state(state: &BlockState) -> Self {
        Self {
            pos: state.pos,
            state: state.state,
            flags: u32::from(state.active),
        }
    }

    /// 转为 [`BlockState`]。
    pub fn to_state(&self) -> BlockState {
        BlockState {
            pos: self.pos,
            state: self.state,
            active: self.flags & 1 != 0,
        }
    }

    /// 写入 20 字节小端布局。
    pub fn encode_into(&self, out: &mut [u8]) {
        debug_assert!(out.len() >= Self::SIZE);
        out[0..4].copy_from_slice(&self.pos.x.to_le_bytes());
        out[4..8].copy_from_slice(&self.pos.y.to_le_bytes());
        out[8..12].copy_from_slice(&self.pos.z.to_le_bytes());
        out[12..16].copy_from_slice(&self.state.to_le_bytes());
        out[16..20].copy_from_slice(&self.flags.to_le_bytes());
    }

    /// 从至少 20 字节的小端布局解码。
    pub fn decode(bytes: &[u8]) -> Result<Self, AbiError> {
        if bytes.len() < Self::SIZE {
            return Err(AbiError::TooShort {
                need: Self::SIZE,
                got: bytes.len(),
            });
        }
        let read_i32 = |offset: usize| {
            let mut array = [0_u8; 4];
            array.copy_from_slice(&bytes[offset..offset + 4]);
            i32::from_le_bytes(array)
        };
        let read_u32 = |offset: usize| {
            let mut array = [0_u8; 4];
            array.copy_from_slice(&bytes[offset..offset + 4]);
            u32::from_le_bytes(array)
        };
        Ok(Self {
            pos: BlockPos {
                x: read_i32(0),
                y: read_i32(4),
                z: read_i32(8),
            },
            state: read_u32(12),
            flags: read_u32(16),
        })
    }
}

/// 编码实体记录批次到输出缓冲（清空并复用容量）。
pub fn encode_entity_records_into(out: &mut Vec<u8>, records: &[EntityRecord]) {
    out.clear();
    let payload_len = records.len() * EntityRecord::SIZE;
    out.reserve(HEADER_LEN + payload_len);
    BatchHeader::new(
        BatchKind::EntityStates,
        records.len() as u32,
        EntityRecord::SIZE as u32,
    )
    .encode_into(out);
    for record in records {
        let start = out.len();
        out.resize(start + EntityRecord::SIZE, 0);
        record.encode_into(&mut out[start..start + EntityRecord::SIZE]);
    }
}

/// 编码实体状态批次到输出缓冲（清空并复用容量）。
pub fn encode_entities_into(out: &mut Vec<u8>, states: &[EntityState]) {
    out.clear();
    let payload_len = states.len() * EntityRecord::SIZE;
    out.reserve(HEADER_LEN + payload_len);
    BatchHeader::new(
        BatchKind::EntityStates,
        states.len() as u32,
        EntityRecord::SIZE as u32,
    )
    .encode_into(out);
    for state in states {
        let start = out.len();
        out.resize(start + EntityRecord::SIZE, 0);
        EntityRecord::from_state(state).encode_into(&mut out[start..start + EntityRecord::SIZE]);
    }
}

/// 编码实体状态批次（新分配）。
pub fn encode_entities(states: &[EntityState]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN + states.len() * EntityRecord::SIZE);
    encode_entities_into(&mut out, states);
    out
}

/// 解码实体记录批次到输出缓冲（清空并复用容量）。
pub fn decode_entity_records_into(
    bytes: &[u8],
    out: &mut Vec<EntityRecord>,
) -> Result<(), AbiError> {
    let (header, payload) = parse_batch(bytes)?;
    if header.kind != BatchKind::EntityStates {
        return Err(AbiError::UnexpectedKind {
            expected: BatchKind::EntityStates,
            actual: header.kind,
        });
    }
    if header.stride as usize != EntityRecord::SIZE {
        return Err(AbiError::StrideMismatch {
            expected: EntityRecord::SIZE as u32,
            actual: header.stride,
        });
    }
    out.clear();
    out.reserve(header.count as usize);
    for chunk in payload.as_chunks::<{ EntityRecord::SIZE }>().0 {
        out.push(EntityRecord::decode(chunk)?);
    }
    Ok(())
}

/// 解码实体状态批次到输出缓冲（清空并复用容量；稳态零分配）。
pub fn decode_entities_into(
    bytes: &[u8],
    out: &mut Vec<EntityState>,
) -> Result<(), AbiError> {
    let (header, payload) = parse_batch(bytes)?;
    if header.kind != BatchKind::EntityStates {
        return Err(AbiError::UnexpectedKind {
            expected: BatchKind::EntityStates,
            actual: header.kind,
        });
    }
    if header.stride as usize != EntityRecord::SIZE {
        return Err(AbiError::StrideMismatch {
            expected: EntityRecord::SIZE as u32,
            actual: header.stride,
        });
    }
    out.clear();
    out.reserve(header.count as usize);
    for chunk in payload.as_chunks::<{ EntityRecord::SIZE }>().0 {
        out.push(EntityRecord::decode(chunk)?.to_state());
    }
    Ok(())
}

/// 解码实体状态批次（新分配）。
pub fn decode_entities(bytes: &[u8]) -> Result<Vec<EntityState>, AbiError> {
    let mut out = Vec::new();
    decode_entities_into(bytes, &mut out)?;
    Ok(out)
}

/// 编码方块记录批次到输出缓冲。
pub fn encode_block_records_into(out: &mut Vec<u8>, records: &[BlockRecord]) {
    out.clear();
    let payload_len = records.len() * BlockRecord::SIZE;
    out.reserve(HEADER_LEN + payload_len);
    BatchHeader::new(
        BatchKind::BlockStates,
        records.len() as u32,
        BlockRecord::SIZE as u32,
    )
    .encode_into(out);
    for record in records {
        let start = out.len();
        out.resize(start + BlockRecord::SIZE, 0);
        record.encode_into(&mut out[start..start + BlockRecord::SIZE]);
    }
}

/// 编码方块状态批次到输出缓冲。
pub fn encode_blocks_into(out: &mut Vec<u8>, states: &[BlockState]) {
    out.clear();
    let payload_len = states.len() * BlockRecord::SIZE;
    out.reserve(HEADER_LEN + payload_len);
    BatchHeader::new(
        BatchKind::BlockStates,
        states.len() as u32,
        BlockRecord::SIZE as u32,
    )
    .encode_into(out);
    for state in states {
        let start = out.len();
        out.resize(start + BlockRecord::SIZE, 0);
        BlockRecord::from_state(state).encode_into(&mut out[start..start + BlockRecord::SIZE]);
    }
}

/// 编码方块状态批次（新分配）。
pub fn encode_blocks(states: &[BlockState]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LEN + states.len() * BlockRecord::SIZE);
    encode_blocks_into(&mut out, states);
    out
}

/// 解码方块状态批次到输出缓冲。
pub fn decode_blocks_into(bytes: &[u8], out: &mut Vec<BlockState>) -> Result<(), AbiError> {
    let (header, payload) = parse_batch(bytes)?;
    if header.kind != BatchKind::BlockStates {
        return Err(AbiError::UnexpectedKind {
            expected: BatchKind::BlockStates,
            actual: header.kind,
        });
    }
    if header.stride as usize != BlockRecord::SIZE {
        return Err(AbiError::StrideMismatch {
            expected: BlockRecord::SIZE as u32,
            actual: header.stride,
        });
    }
    out.clear();
    out.reserve(header.count as usize);
    for chunk in payload.as_chunks::<{ BlockRecord::SIZE }>().0 {
        out.push(BlockRecord::decode(chunk)?.to_state());
    }
    Ok(())
}

/// 解码方块状态批次（新分配）。
pub fn decode_blocks(bytes: &[u8]) -> Result<Vec<BlockState>, AbiError> {
    let mut out = Vec::new();
    decode_blocks_into(bytes, &mut out)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_entity(id: u64, alive: bool) -> EntityState {
        EntityState {
            entity_id: id,
            type_raw_id: RawId::new(54),
            pos: [id as f64, 64.5, -(id as f64)],
            yaw: 90.0,
            pitch: -12.5,
            alive,
        }
    }

    #[test]
    fn header_roundtrip_and_validation() {
        let mut bytes = Vec::new();
        let header = BatchHeader::new(BatchKind::EntityStates, 3, 96);
        header.encode_into(&mut bytes);
        assert_eq!(bytes.len(), HEADER_LEN);
        assert_eq!(BatchHeader::parse(&bytes).unwrap(), header);
        assert_eq!(
            BatchHeader::parse(&bytes[..8]),
            Err(AbiError::TooShort {
                need: HEADER_LEN,
                got: 8
            })
        );

        let mut bad_magic = bytes.clone();
        bad_magic[0] = b'X';
        assert_eq!(BatchHeader::parse(&bad_magic), Err(AbiError::BadMagic));

        let mut bad_version = bytes.clone();
        bad_version[4..6].copy_from_slice(&2_u16.to_le_bytes());
        assert_eq!(
            BatchHeader::parse(&bad_version),
            Err(AbiError::UnsupportedVersion(2))
        );

        let mut bad_len = bytes.clone();
        bad_len.push(0);
        assert!(matches!(
            parse_batch(&bad_len),
            Err(AbiError::PayloadLength { .. })
        ));
    }

    #[test]
    fn entity_batch_roundtrip_zero_alloc_reuse() {
        let states: Vec<EntityState> = (0..10_000)
            .map(|index| sample_entity(index as u64, index % 7 != 0))
            .collect();
        let mut bytes = Vec::new();
        encode_entities_into(&mut bytes, &states);
        assert_eq!(
            bytes.len(),
            HEADER_LEN + states.len() * ENTITY_RECORD_SIZE
        );
        let (header, payload) = parse_batch(&bytes).unwrap();
        assert_eq!(header.kind, BatchKind::EntityStates);
        assert_eq!(header.count as usize, states.len());
        assert_eq!(payload.len(), states.len() * ENTITY_RECORD_SIZE);

        let mut decoded = Vec::new();
        decode_entities_into(&bytes, &mut decoded).unwrap();
        assert_eq!(decoded, states);
        let capacity = decoded.capacity();
        // 复用缓冲再次解码不重新分配。
        decode_entities_into(&bytes, &mut decoded).unwrap();
        assert_eq!(decoded.capacity(), capacity);

        // 记录级保留预留字段。
        let record = EntityRecord::from_state(&sample_entity(5, true));
        let mut raw = [0_u8; ENTITY_RECORD_SIZE];
        record.encode_into(&mut raw);
        assert_eq!(EntityRecord::decode(&raw).unwrap(), record);
        assert_eq!(record.health, 20.0);
    }

    #[test]
    fn block_batch_roundtrip_and_kind_mismatch() {
        let states = vec![
            BlockState {
                pos: BlockPos { x: 1, y: 2, z: 3 },
                state: 0x1234,
                active: true,
            },
            BlockState {
                pos: BlockPos {
                    x: -4,
                    y: 64,
                    z: 100,
                },
                state: 7,
                active: false,
            },
        ];
        let bytes = encode_blocks(&states);
        assert_eq!(bytes.len(), HEADER_LEN + 2 * BLOCK_RECORD_SIZE);
        assert_eq!(decode_blocks(&bytes).unwrap(), states);

        let mut decoded = Vec::new();
        let err = decode_blocks_into(&encode_entities(&[]), &mut decoded).unwrap_err();
        assert!(matches!(err, AbiError::UnexpectedKind { .. }));

        let mut wrong_stride = Vec::new();
        BatchHeader::new(BatchKind::BlockStates, 0, 4).encode_into(&mut wrong_stride);
        assert!(matches!(
            decode_blocks(&wrong_stride),
            Err(AbiError::StrideMismatch { .. })
        ));
    }
}
