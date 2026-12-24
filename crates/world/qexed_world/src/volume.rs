//! `DensityVolume`: a rectangular lattice of block coordinates used to sample
//! density functions (mirrors `net.minecraft.world.level.levelgen.densityfunction.DensityVolume`).

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DensityVolume {
    pub size_x: i32,
    pub size_y: i32,
    pub size_z: i32,
    pub min_block_x: i32,
    pub min_block_y: i32,
    pub min_block_z: i32,
    pub step_block_x: i32,
    pub step_block_y: i32,
    pub step_block_z: i32,
}

impl DensityVolume {
    pub fn new(
        size_x: i32,
        size_y: i32,
        size_z: i32,
        min_block_x: i32,
        min_block_y: i32,
        min_block_z: i32,
    ) -> Self {
        Self::with_step(
            size_x,
            size_y,
            size_z,
            min_block_x,
            min_block_y,
            min_block_z,
            1,
            1,
            1,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn with_step(
        size_x: i32,
        size_y: i32,
        size_z: i32,
        min_block_x: i32,
        min_block_y: i32,
        min_block_z: i32,
        step_block_x: i32,
        step_block_y: i32,
        step_block_z: i32,
    ) -> Self {
        assert!(
            size_x > 0 && size_y > 0 && size_z > 0,
            "volume size must be positive"
        );
        assert!(step_block_x > 0 && step_block_y > 0 && step_block_z > 0);
        Self {
            size_x,
            size_y,
            size_z,
            min_block_x,
            min_block_y,
            min_block_z,
            step_block_x,
            step_block_y,
            step_block_z,
        }
    }

    #[inline]
    pub fn block_x(&self, x: i32) -> i32 {
        self.min_block_x + x * self.step_block_x
    }

    #[inline]
    pub fn block_y(&self, y: i32) -> i32 {
        self.min_block_y + y * self.step_block_y
    }

    #[inline]
    pub fn block_z(&self, z: i32) -> i32 {
        self.min_block_z + z * self.step_block_z
    }

    #[inline]
    pub fn max_block_x(&self) -> i32 {
        self.block_x(self.size_x - 1)
    }

    #[inline]
    pub fn max_block_y(&self) -> i32 {
        self.block_y(self.size_y - 1)
    }

    #[inline]
    pub fn max_block_z(&self) -> i32 {
        self.block_z(self.size_z - 1)
    }

    #[inline]
    pub fn size(&self) -> usize {
        (self.size_x as usize) * (self.size_y as usize) * (self.size_z as usize)
    }

    #[inline]
    pub fn stride_x(&self) -> usize {
        (self.size_z as usize) * (self.size_y as usize)
    }

    #[inline]
    pub fn stride_z(&self) -> usize {
        self.size_y as usize
    }

    /// `indexY + (indexZ + indexX * sizeZ) * sizeY`.
    #[inline]
    pub fn index_unchecked(&self, x: i32, y: i32, z: i32) -> usize {
        y as usize + (z as usize + (x as usize) * (self.size_z as usize)) * (self.size_y as usize)
    }

    pub fn fits_on_grid(&self, step_x: i32, step_y: i32, step_z: i32) -> bool {
        (self.size_x == 1 || self.step_block_x % step_x == 0)
            && (self.size_y == 1 || self.step_block_y % step_y == 0)
            && (self.size_z == 1 || self.step_block_z % step_z == 0)
            && self.min_block_x.rem_euclid(step_x) == 0
            && self.min_block_y.rem_euclid(step_y) == 0
            && self.min_block_z.rem_euclid(step_z) == 0
    }

    /// Index of a block position when it lies on this volume's lattice, else `-1`.
    pub fn index_of_block(&self, block_x: i32, block_y: i32, block_z: i32) -> i32 {
        let rx = block_x - self.min_block_x;
        let ry = block_y - self.min_block_y;
        let rz = block_z - self.min_block_z;
        if self.step_block_x == 1 && self.step_block_y == 1 && self.step_block_z == 1 {
            if rx >= 0
                && ry >= 0
                && rz >= 0
                && rx < self.size_x
                && ry < self.size_y
                && rz < self.size_z
            {
                return self.index_unchecked(rx, ry, rz) as i32;
            }
            return -1;
        }
        if rx >= 0
            && ry >= 0
            && rz >= 0
            && rx < self.size_x * self.step_block_x
            && ry < self.size_y * self.step_block_y
            && rz < self.size_z * self.step_block_z
            && rx % self.step_block_x == 0
            && ry % self.step_block_y == 0
            && rz % self.step_block_z == 0
        {
            return self.index_unchecked(
                rx / self.step_block_x,
                ry / self.step_block_y,
                rz / self.step_block_z,
            ) as i32;
        }
        -1
    }
}
