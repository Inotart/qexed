//! Port of vanilla 26.4.1 `NoiseChunk` and `NoiseColumn`.

use std::sync::Arc;

use crate::density::{Sampler, SamplerContext};
use crate::generator::aquifer::{AIR, Aquifer, SOLID, Substance};
use crate::volume::DensityVolume;

#[derive(Clone)]
pub struct NoiseColumn {
    pub min_block_y: i32,
    pub blocks: Vec<Substance>,
    pub fluid_updates: Vec<bool>,
    pub top_index_y: i32,
    pub surface_gradient_x: i32,
    pub surface_gradient_z: i32,
}

impl NoiseColumn {
    pub fn new(min_block_y: i32, size_y: usize) -> Self {
        Self {
            min_block_y,
            blocks: vec![AIR; size_y],
            fluid_updates: vec![false; size_y],
            top_index_y: -1,
            surface_gradient_x: 0,
            surface_gradient_z: 0,
        }
    }

    pub fn block_y(&self, index_y: i32) -> i32 {
        index_y + self.min_block_y
    }

    pub fn get_block_for_index(&self, index_y: i32) -> Substance {
        if index_y >= 0 && (index_y as usize) < self.blocks.len() {
            self.blocks[index_y as usize]
        } else {
            AIR
        }
    }

    pub fn schedule_fluid_update_for_index(&self, index_y: i32) -> bool {
        index_y >= 0
            && (index_y as usize) < self.fluid_updates.len()
            && self.fluid_updates[index_y as usize]
    }

    pub fn get_ceiling_below_index(&self, index_y: i32) -> i32 {
        for probe in (0..index_y).rev() {
            if self.get_block_for_index(probe) != SOLID {
                return probe + 1;
            }
        }
        -20000000
    }

    pub fn top_block_y(&self) -> i32 {
        self.min_block_y + self.top_index_y
    }

    pub fn max_block_y(&self) -> i32 {
        self.min_block_y + self.blocks.len() as i32 - 1
    }

    pub fn is_empty(&self, block_y: i32) -> bool {
        self.get_block_for_index(block_y - self.min_block_y) == AIR
    }

    pub fn set_solid(&mut self, block_y: i32) {
        let index_y = block_y - self.min_block_y;
        if index_y >= 0 && (index_y as usize) < self.blocks.len() {
            self.blocks[index_y as usize] = SOLID;
            self.top_index_y = self.top_index_y.max(index_y);
        }
    }

    pub fn find_top_solid_block_y(&self) -> i32 {
        for index_y in (0..=self.top_index_y).rev() {
            if self.get_block_for_index(index_y) == SOLID {
                return self.min_block_y + index_y;
            }
        }
        self.min_block_y - 1
    }
}

pub struct NoiseChunk {
    pub volume: DensityVolume,
    pub aquifer: Aquifer,
    density_buffer: Vec<f32>,
    column_max_ys: Vec<i32>,
    mutable_column: NoiseColumn,
}

impl NoiseChunk {
    pub fn new(
        volume: DensityVolume,
        final_density: &Arc<dyn Sampler>,
        mut aquifer: Aquifer,
        ctx: &mut SamplerContext,
    ) -> Self {
        let n = volume.size();
        let mut density_buffer = vec![0.0f32; n];
        final_density.sample_volume(ctx, &mut density_buffer, &volume);

        let mut column_max_ys = vec![-1i32; (volume.size_x * volume.size_z) as usize];
        for z in 0..volume.size_z {
            for x in 0..volume.size_x {
                column_max_ys[(x + z * volume.size_x) as usize] =
                    Self::find_column_max_y(&volume, x, z, &density_buffer, &mut aquifer, ctx);
            }
        }
        let mutable_column = NoiseColumn::new(volume.min_block_y, volume.size_y as usize);
        Self {
            volume,
            aquifer,
            density_buffer,
            column_max_ys,
            mutable_column,
        }
    }

    fn find_column_max_y(
        volume: &DensityVolume,
        x: i32,
        z: i32,
        density_buffer: &[f32],
        aquifer: &mut Aquifer,
        ctx: &mut SamplerContext,
    ) -> i32 {
        let block_x = volume.block_x(x);
        let block_z = volume.block_z(z);
        let mut index = volume.index_unchecked(x, volume.size_y - 1, z);
        for y in (0..volume.size_y).rev() {
            let block_y = volume.block_y(y);
            let density = density_buffer[index];
            let substance =
                aquifer.compute_substance(block_x, block_y, block_z, density as f64, ctx);
            if substance != AIR {
                return y;
            }
            if y > 0 {
                index -= 1;
            }
        }
        -1
    }

    fn get_column_max_y(&self, x: i32, z: i32) -> i32 {
        self.column_max_ys[(x + z * self.volume.size_x) as usize]
    }

    pub fn column_max_ys(&self) -> &[i32] {
        &self.column_max_ys
    }

    pub fn prepare_column(&mut self, x: i32, z: i32, ctx: &mut SamplerContext) -> NoiseColumn {
        let max_y = self.get_column_max_y(x, z);
        let grad_x = self.get_column_max_y((x + 1).min(self.volume.size_x - 1), z)
            - self.get_column_max_y((x - 1).max(0), z);
        let grad_z = self.get_column_max_y(x, (z + 1).min(self.volume.size_z - 1))
            - self.get_column_max_y(x, (z - 1).max(0));
        let column = &mut self.mutable_column;
        column.blocks.fill(AIR);
        column.fluid_updates.fill(false);
        column.top_index_y = max_y;
        column.surface_gradient_x = grad_x;
        column.surface_gradient_z = grad_z;
        let block_x = self.volume.block_x(x);
        let block_z = self.volume.block_z(z);
        let mut density_index = self.volume.index_unchecked(x, 0, z);
        for y in 0..=max_y {
            let block_y = self.volume.block_y(y);
            let density = self.density_buffer[density_index];
            density_index += 1;
            let substance =
                self.aquifer
                    .compute_substance(block_x, block_y, block_z, density as f64, ctx);
            if substance != AIR {
                column.blocks[y as usize] = substance;
                if substance != SOLID && self.aquifer.should_schedule_fluid_update {
                    column.fluid_updates[y as usize] = true;
                }
            }
        }
        self.mutable_column.clone()
    }
}
