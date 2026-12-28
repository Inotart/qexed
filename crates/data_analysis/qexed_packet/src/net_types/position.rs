#[derive(Debug, Default, PartialEq, Clone)]
pub struct Position {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl Position {
    /// `BlockPos.asLong()`：`(x & 0x3FFFFFF) << 38 | (z & 0x3FFFFFF) << 12 | (y & 0xFFF)`。
    pub const fn packed(&self) -> i64 {
        let x_part = (self.x as i64) & 0x3FFFFFF;
        let z_part = (self.z as i64) & 0x3FFFFFF;
        let y_part = (self.y as i64) & 0xFFF;
        (x_part << 38) | (z_part << 12) | y_part
    }

    /// `BlockPos.of(long)`：从 `packed()` 的 64 位打包值还原坐标（含符号扩展）。
    pub const fn unpack(packed: i64) -> Self {
        let x = ((packed >> 38) << 26) >> 26;
        let y = ((packed << 52) >> 52) as i32;
        let z = ((packed << 26) >> 38) as i32;
        Self { x: x as i32, y, z }
    }
}
