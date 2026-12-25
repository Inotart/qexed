//! Port of vanilla 26.4.1 `Aquifer.NoiseBasedAquifer`.

use std::collections::HashMap;
use std::sync::Arc;

use crate::density::{Sampler, SamplerContext};
use crate::generator::settings::{FluidStatus, GlobalFluidPicker};
use crate::math;
use crate::noise::random::PositionalRandomFactory;
use crate::volume::DensityVolume;

const SURFACE_SAMPLING_OFFSETS_IN_CHUNKS: &[(i32, i32)] = &[
    (0, 0),
    (-2, -1),
    (-1, -1),
    (0, -1),
    (1, -1),
    (-3, 0),
    (-2, 0),
    (-1, 0),
    (1, 0),
    (-2, 1),
    (-1, 1),
    (0, 1),
    (1, 1),
];

const FLOWING_UPDATE_SIMILARITY: f64 = 1.0 - (144.0 - 100.0) / 25.0;
const WAY_BELOW_MIN_Y: i32 = -32512;

/// Return value of `compute_substance`: `None` = air, `Some(0)` = solid, `Some(state_id)` = fluid.
pub type Substance = Option<u32>;
pub const SOLID: Substance = Some(0);
pub const AIR: Substance = None;

/// Global fluid picker used before aquifer cells are evaluated.
/// The default overworld picker is inlined to avoid a dynamic call per air block.
pub enum FluidPicker {
    Global(GlobalFluidPicker),
    Custom(Box<dyn Fn(i32, i32, i32) -> FluidStatus>),
}

impl FluidPicker {
    #[inline]
    fn pick(&self, x: i32, y: i32, z: i32) -> FluidStatus {
        match self {
            FluidPicker::Global(p) => p.pick(y),
            FluidPicker::Custom(f) => f(x, y, z),
        }
    }
}

impl From<GlobalFluidPicker> for FluidPicker {
    fn from(p: GlobalFluidPicker) -> Self {
        FluidPicker::Global(p)
    }
}

impl From<Box<dyn Fn(i32, i32, i32) -> FluidStatus>> for FluidPicker {
    fn from(f: Box<dyn Fn(i32, i32, i32) -> FluidStatus>) -> Self {
        FluidPicker::Custom(f)
    }
}

pub struct Aquifer {
    barrier: Arc<dyn Sampler>,
    fluid_level_floodedness: Arc<dyn Sampler>,
    fluid_level_spread: Arc<dyn Sampler>,
    lava: Arc<dyn Sampler>,
    exclusion: Arc<dyn Sampler>,
    surface_level: Arc<dyn Sampler>,
    positional_random_factory: PositionalRandomFactory,
    aquifer_cache: Vec<Option<FluidStatus>>,
    aquifer_location_cache: Vec<Option<(i32, i32, i32)>>,
    global_fluid_picker: FluidPicker,
    pub skip_sampling_above_y: i32,
    pub min_grid_x: i32,
    pub min_grid_y: i32,
    pub min_grid_z: i32,
    pub grid_size_x: i32,
    pub grid_size_z: i32,
    surface_level_cache: HashMap<(i32, i32), i32>,
    water_state_id: u32,
    lava_state_id: u32,
    pub should_schedule_fluid_update: bool,
}

impl Aquifer {
    pub fn disabled(
        global_fluid_picker: impl Into<FluidPicker>,
        water_state_id: u32,
        lava_state_id: u32,
    ) -> Self {
        let global_fluid_picker = global_fluid_picker.into();
        let c = Arc::new(crate::density::ConstantSampler(0.0)) as Arc<dyn Sampler>;
        Self {
            barrier: c.clone(),
            fluid_level_floodedness: c.clone(),
            fluid_level_spread: c.clone(),
            lava: c.clone(),
            exclusion: c.clone(),
            surface_level: c,
            positional_random_factory: PositionalRandomFactory::Xoroshiro { lo: 0, hi: 0 },
            aquifer_cache: Vec::new(),
            aquifer_location_cache: Vec::new(),
            global_fluid_picker,
            skip_sampling_above_y: i32::MAX,
            min_grid_x: 0,
            min_grid_y: 0,
            min_grid_z: 0,
            grid_size_x: 0,
            grid_size_z: 0,
            surface_level_cache: HashMap::new(),
            water_state_id,
            lava_state_id,
            should_schedule_fluid_update: false,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new(
        barrier: Arc<dyn Sampler>,
        fluid_level_floodedness: Arc<dyn Sampler>,
        fluid_level_spread: Arc<dyn Sampler>,
        lava: Arc<dyn Sampler>,
        exclusion: Arc<dyn Sampler>,
        surface_level: Arc<dyn Sampler>,
        positional_random_factory: PositionalRandomFactory,
        volume: &DensityVolume,
        global_fluid_picker: impl Into<FluidPicker>,
        water_state_id: u32,
        lava_state_id: u32,
        ctx: &mut SamplerContext,
    ) -> Self {
        let global_fluid_picker = global_fluid_picker.into();
        let min_grid_x = grid_x(volume.min_block_x + -5);
        let max_grid_x = grid_x(volume.max_block_x() + -5) + 1;
        let grid_size_x = max_grid_x - min_grid_x + 1;
        let min_grid_y = grid_y(volume.min_block_y + 1) - 1;
        let max_grid_y = grid_y(volume.max_block_y() + 1) + 1;
        let grid_size_y = max_grid_y - min_grid_y + 1;
        let min_grid_z = grid_z(volume.min_block_z + -5);
        let max_grid_z = grid_z(volume.max_block_z() + -5) + 1;
        let grid_size_z = max_grid_z - min_grid_z + 1;
        let total = (grid_size_x * grid_size_y * grid_size_z) as usize;

        let mut aq = Self {
            barrier,
            fluid_level_floodedness: fluid_level_floodedness,
            fluid_level_spread: fluid_level_spread,
            lava,
            exclusion,
            surface_level,
            positional_random_factory,
            aquifer_cache: vec![None; total],
            aquifer_location_cache: vec![None; total],
            global_fluid_picker,
            skip_sampling_above_y: 0,
            min_grid_x,
            min_grid_y,
            min_grid_z,
            grid_size_x,
            grid_size_z,
            surface_level_cache: HashMap::new(),
            water_state_id,
            lava_state_id,
            should_schedule_fluid_update: false,
        };

        let max_surface = aq.max_surface_level(
            from_grid_x(min_grid_x, 0),
            from_grid_z(min_grid_z, 0),
            from_grid_x(max_grid_x, 9),
            from_grid_z(max_grid_z, 9),
            ctx,
        );
        let max_adjusted = aq.adjust_surface_level(max_surface);
        let skip_grid_y = grid_y(max_adjusted + 12) + 1;
        aq.skip_sampling_above_y = from_grid_y(skip_grid_y, 11) - 1;
        aq
    }

    fn surface_level(&mut self, block_x: i32, block_z: i32, ctx: &mut SamplerContext) -> i32 {
        let qx = quart_to_block(quart_from_block(block_x));
        let qz = quart_to_block(quart_from_block(block_z));
        *self.surface_level_cache.entry((qx, qz)).or_insert_with(|| {
            math::floor_f(self.surface_level.sample_value(ctx, qx, 0, qz)) as i32
        })
    }

    fn max_surface_level(
        &mut self,
        min_block_x: i32,
        min_block_z: i32,
        max_block_x: i32,
        max_block_z: i32,
        ctx: &mut SamplerContext,
    ) -> i32 {
        let min_qx = quart_from_block(min_block_x);
        let max_qx = quart_from_block(max_block_x);
        let min_qz = quart_from_block(min_block_z);
        let max_qz = quart_from_block(max_block_z);
        let volume = DensityVolume::with_step(
            max_qx - min_qx + 1,
            1,
            max_qz - min_qz + 1,
            quart_to_block(min_qx),
            0,
            quart_to_block(min_qz),
            4,
            1,
            4,
        );
        let mut buf = vec![0.0f32; volume.size()];
        self.surface_level.sample_volume(ctx, &mut buf, &volume);
        let mut max_y = i32::MIN;
        for x in 0..volume.size_x {
            for z in 0..volume.size_z {
                let level = math::floor_f(buf[volume.index_unchecked(x, 0, z)]) as i32;
                self.surface_level_cache
                    .insert((volume.block_x(x), volume.block_z(z)), level);
                if level > max_y {
                    max_y = level;
                }
            }
        }
        max_y
    }

    fn get_index(&self, grid_x: i32, grid_y: i32, grid_z: i32) -> usize {
        let x = grid_x - self.min_grid_x;
        let y = grid_y - self.min_grid_y;
        let z = grid_z - self.min_grid_z;
        ((y * self.grid_size_z + z) * self.grid_size_x + x) as usize
    }

    /// True when `compute_substance` would return `AIR` for this block Y
    /// without evaluating aquifer cells or a custom picker. This is the common
    /// case for all air above the aquifer sampling ceiling.
    #[inline]
    pub fn is_obviously_air_above(&self, block_y: i32) -> bool {
        match &self.global_fluid_picker {
            FluidPicker::Global(p) => {
                block_y >= p.max_fluid_level
                    && (self.aquifer_cache.is_empty()
                        || block_y > self.skip_sampling_above_y)
            }
            FluidPicker::Custom(_) => false,
        }
    }

    pub fn compute_substance(
        &mut self,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        density: f64,
        ctx: &mut SamplerContext,
    ) -> Substance {
        if density > 0.0 {
            self.should_schedule_fluid_update = false;
            return SOLID;
        }
        let global = self.global_fluid_picker.pick(block_x, block_y, block_z);
        if self.aquifer_cache.is_empty() {
            self.should_schedule_fluid_update = false;
            return fluid_at(global, block_y);
        }
        if block_y > self.skip_sampling_above_y {
            self.should_schedule_fluid_update = false;
            return fluid_at(global, block_y);
        }
        if fluid_at(global, block_y) == Some(self.lava_state_id()) {
            self.should_schedule_fluid_update = false;
            return Some(self.lava_state_id());
        }

        let x_anchor = grid_x(block_x + -5);
        let y_anchor = grid_y(block_y + 1);
        let z_anchor = grid_z(block_z + -5);
        let mut dist = [i32::MAX; 4];
        let mut closest = [0usize; 4];

        for x1 in 0..=1 {
            for y1 in -1..=1 {
                for z1 in 0..=1 {
                    let gx = x_anchor + x1;
                    let gy = y_anchor + y1;
                    let gz = z_anchor + z1;
                    let index = self.get_index(gx, gy, gz);
                    let location = match self.aquifer_location_cache[index] {
                        Some(loc) => loc,
                        None => {
                            let mut random = self.positional_random_factory.at(gx, gy, gz);
                            let loc = (
                                from_grid_x(gx, random.next_int_bound(10)),
                                from_grid_y(gy, random.next_int_bound(9)),
                                from_grid_z(gz, random.next_int_bound(10)),
                            );
                            self.aquifer_location_cache[index] = Some(loc);
                            loc
                        }
                    };
                    let dx = location.0 - block_x;
                    let dy = location.1 - block_y;
                    let dz = location.2 - block_z;
                    let new_dist = dx * dx + dy * dy + dz * dz;
                    if dist[0] >= new_dist {
                        closest[3] = closest[2];
                        closest[2] = closest[1];
                        closest[1] = closest[0];
                        closest[0] = index;
                        dist[3] = dist[2];
                        dist[2] = dist[1];
                        dist[1] = dist[0];
                        dist[0] = new_dist;
                    } else if dist[1] >= new_dist {
                        closest[3] = closest[2];
                        closest[2] = closest[1];
                        closest[1] = index;
                        dist[3] = dist[2];
                        dist[2] = dist[1];
                        dist[1] = new_dist;
                    } else if dist[2] >= new_dist {
                        closest[3] = closest[2];
                        closest[2] = index;
                        dist[3] = dist[2];
                        dist[2] = new_dist;
                    } else if dist[3] >= new_dist {
                        closest[3] = index;
                        dist[3] = new_dist;
                    }
                }
            }
        }

        let status1 = self.get_aquifer_status(closest[0], ctx);
        let sim12 = similarity(dist[0], dist[1]);
        let fluid_state = fluid_at(status1, block_y);
        if sim12 <= 0.0 {
            if sim12 >= FLOWING_UPDATE_SIMILARITY {
                let status2 = self.get_aquifer_status(closest[1], ctx);
                self.should_schedule_fluid_update = status1 != status2;
            } else {
                self.should_schedule_fluid_update = false;
            }
            return fluid_state;
        }
        let below = self.global_fluid_picker.pick(block_x, block_y - 1, block_z);
        if fluid_state == Some(self.water_state_id())
            && fluid_at(below, block_y - 1) == Some(self.lava_state_id())
        {
            self.should_schedule_fluid_update = true;
            return fluid_state;
        }

        let mut barrier_noise_value = f64::NAN;
        let status2 = self.get_aquifer_status(closest[1], ctx);
        let barrier12 = sim12
            * self.calculate_pressure(
                block_x,
                block_y,
                block_z,
                &mut barrier_noise_value,
                &status1,
                &status2,
                ctx,
            );
        if density + barrier12 > 0.0 {
            self.should_schedule_fluid_update = false;
            return SOLID;
        }

        let status3 = self.get_aquifer_status(closest[2], ctx);
        let sim13 = similarity(dist[0], dist[2]);
        if sim13 > 0.0 {
            let barrier13 = sim12
                * sim13
                * self.calculate_pressure(
                    block_x,
                    block_y,
                    block_z,
                    &mut barrier_noise_value,
                    &status1,
                    &status3,
                    ctx,
                );
            if density + barrier13 > 0.0 {
                self.should_schedule_fluid_update = false;
                return SOLID;
            }
        }
        let sim23 = similarity(dist[1], dist[2]);
        if sim23 > 0.0 {
            let barrier23 = sim12
                * sim23
                * self.calculate_pressure(
                    block_x,
                    block_y,
                    block_z,
                    &mut barrier_noise_value,
                    &status2,
                    &status3,
                    ctx,
                );
            if density + barrier23 > 0.0 {
                self.should_schedule_fluid_update = false;
                return SOLID;
            }
        }

        let may_flow12 = status1 != status2;
        let may_flow23 = sim23 >= FLOWING_UPDATE_SIMILARITY && status2 != status3;
        let may_flow13 = sim13 >= FLOWING_UPDATE_SIMILARITY && status1 != status3;
        if !may_flow12 && !may_flow23 && !may_flow13 {
            let status4 = self.get_aquifer_status(closest[3], ctx);
            self.should_schedule_fluid_update = sim13 >= FLOWING_UPDATE_SIMILARITY
                && similarity(dist[0], dist[3]) >= FLOWING_UPDATE_SIMILARITY
                && status1 != status4;
        } else {
            self.should_schedule_fluid_update = true;
        }
        fluid_state
    }

    fn get_aquifer_status(&mut self, index: usize, ctx: &mut SamplerContext) -> FluidStatus {
        if let Some(s) = self.aquifer_cache[index] {
            return s;
        }
        let (x, y, z) = self.aquifer_location_cache[index].unwrap();
        let s = self.compute_fluid(x, y, z, ctx);
        self.aquifer_cache[index] = Some(s);
        s
    }

    fn compute_fluid(&mut self, x: i32, y: i32, z: i32, ctx: &mut SamplerContext) -> FluidStatus {
        let global = self.global_fluid_picker.pick(x, y, z);
        let mut lowest_preliminary_surface = i32::MAX;
        let top_of_cell = y + 12;
        let bottom_of_cell = y - 12;
        let mut surface_at_center_under_global_fluid = false;

        for &(ox, oz) in SURFACE_SAMPLING_OFFSETS_IN_CHUNKS {
            let sample_x = x + (ox << 4);
            let sample_z = z + (oz << 4);
            let surface_level = self.surface_level(sample_x, sample_z, ctx);
            let adjusted = self.adjust_surface_level(surface_level);
            let start = ox == 0 && oz == 0;
            if start && bottom_of_cell > adjusted {
                return global;
            }
            let pokes_above = top_of_cell > adjusted;
            if pokes_above || start {
                let global_at_surface = self.global_fluid_picker.pick(sample_x, adjusted, sample_z);
                if fluid_at(global_at_surface, adjusted).is_some() {
                    if start {
                        surface_at_center_under_global_fluid = true;
                    }
                    if pokes_above {
                        return global_at_surface;
                    }
                }
            }
            lowest_preliminary_surface = lowest_preliminary_surface.min(surface_level);
        }

        let fluid_surface_level = self.compute_surface_level(
            x,
            y,
            z,
            &global,
            lowest_preliminary_surface,
            surface_at_center_under_global_fluid,
            ctx,
        );
        FluidStatus {
            fluid_level: fluid_surface_level,
            fluid_type: self.compute_fluid_type(x, y, z, &global, fluid_surface_level, ctx),
        }
    }

    fn adjust_surface_level(&self, preliminary: i32) -> i32 {
        preliminary + 8
    }

    fn compute_surface_level(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        global: &FluidStatus,
        lowest_surface_level: i32,
        surface_at_center_under_global_fluid: bool,
        ctx: &mut SamplerContext,
    ) -> i32 {
        let (partially_floodedness, fully_floodedness) =
            if self.exclusion.sample_value(ctx, x, y, z) > 0.0 {
                (-1.0, -1.0)
            } else {
                let distance_below_surface = self.adjust_surface_level(lowest_surface_level) - y;
                let floodedness_factor = if surface_at_center_under_global_fluid {
                    clamped_map(distance_below_surface as f64, 0.0, 64.0, 1.0, 0.0)
                } else {
                    0.0
                };
                let floodedness_noise = self
                    .fluid_level_floodedness
                    .sample_value(ctx, x, y, z)
                    .clamp(-1.0, 1.0) as f64;
                let full_threshold = map(floodedness_factor, 1.0, 0.0, -0.3, 0.8);
                let partial_threshold = map(floodedness_factor, 1.0, 0.0, -0.8, 0.4);
                (
                    floodedness_noise - partial_threshold,
                    floodedness_noise - full_threshold,
                )
            };

        if fully_floodedness > 0.0 {
            global.fluid_level
        } else if partially_floodedness > 0.0 {
            self.compute_randomized_fluid_surface_level(x, y, z, lowest_surface_level, ctx)
        } else {
            WAY_BELOW_MIN_Y
        }
    }

    fn compute_randomized_fluid_surface_level(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        lowest_surface_level: i32,
        ctx: &mut SamplerContext,
    ) -> i32 {
        let cell_x = math::floor_div(x, 16);
        let cell_y = math::floor_div(y, 40);
        let cell_z = math::floor_div(z, 16);
        let middle_y = cell_y * 40 + 20;
        let spread = self
            .fluid_level_spread
            .sample_value(ctx, cell_x, cell_y, cell_z) as f64
            * 10.0;
        let quantized = math::floor_i(spread / 3.0) * 3;
        lowest_surface_level.min(middle_y + quantized)
    }

    fn compute_fluid_type(
        &mut self,
        x: i32,
        y: i32,
        z: i32,
        global: &FluidStatus,
        fluid_surface_level: i32,
        ctx: &mut SamplerContext,
    ) -> u32 {
        let mut fluid_type = global.fluid_type;
        if fluid_surface_level <= -10
            && fluid_surface_level != WAY_BELOW_MIN_Y
            && global.fluid_type != self.lava_state_id()
        {
            let cell_x = math::floor_div(x, 64);
            let cell_y = math::floor_div(y, 40);
            let cell_z = math::floor_div(z, 64);
            let lava_noise = self.lava.sample_value(ctx, cell_x, cell_y, cell_z) as f64;
            if lava_noise.abs() > 0.3 {
                fluid_type = self.lava_state_id();
            }
        }
        fluid_type
    }

    fn calculate_pressure(
        &mut self,
        block_x: i32,
        block_y: i32,
        block_z: i32,
        barrier_noise_value: &mut f64,
        s1: &FluidStatus,
        s2: &FluidStatus,
        ctx: &mut SamplerContext,
    ) -> f64 {
        let t1 = fluid_at(*s1, block_y);
        let t2 = fluid_at(*s2, block_y);
        let lava = self.lava_state_id();
        let water = self.water_state_id();
        if (t1 == Some(lava) && t2 == Some(water)) || (t1 == Some(water) && t2 == Some(lava)) {
            return 2.0;
        }
        let fluid_y_diff = (s1.fluid_level - s2.fluid_level).abs();
        if fluid_y_diff == 0 {
            return 0.0;
        }
        let average = 0.5 * (s1.fluid_level + s2.fluid_level) as f64;
        let how_far_above = block_y as f64 + 0.5 - average;
        let base = fluid_y_diff as f64 / 2.0;
        let distance_to_middle = base - how_far_above.abs();
        let gradient = if how_far_above > 0.0 {
            let center = 0.0 + distance_to_middle;
            if center > 0.0 {
                center / 1.5
            } else {
                center / 2.5
            }
        } else {
            let center = 3.0 + distance_to_middle;
            if center > 0.0 {
                center / 3.0
            } else {
                center / 10.0
            }
        };
        let noise_value = if !(-2.0..=2.0).contains(&gradient) {
            0.0
        } else if barrier_noise_value.is_nan() {
            let v = self.barrier.sample_value(ctx, block_x, block_y, block_z) as f64;
            *barrier_noise_value = v;
            v
        } else {
            *barrier_noise_value
        };
        2.0 * (noise_value + gradient)
    }

    fn water_state_id(&self) -> u32 {
        self.water_state_id
    }
    fn lava_state_id(&self) -> u32 {
        self.lava_state_id
    }
}

fn fluid_at(status: FluidStatus, y: i32) -> Option<u32> {
    status.at(y)
}

fn similarity(d1: i32, d2: i32) -> f64 {
    1.0 - (d2 - d1) as f64 / 25.0
}

fn grid_x(block: i32) -> i32 {
    block >> 4
}
fn from_grid_x(grid: i32, offset: i32) -> i32 {
    (grid << 4) + offset
}
fn grid_y(block: i32) -> i32 {
    math::floor_div(block, 12)
}
fn from_grid_y(grid: i32, offset: i32) -> i32 {
    grid * 12 + offset
}
fn grid_z(block: i32) -> i32 {
    block >> 4
}
fn from_grid_z(grid: i32, offset: i32) -> i32 {
    (grid << 4) + offset
}
fn quart_from_block(block: i32) -> i32 {
    block >> 2
}
fn quart_to_block(quart: i32) -> i32 {
    quart << 2
}

fn map(value: f64, old_min: f64, old_max: f64, new_min: f64, new_max: f64) -> f64 {
    new_min + (value - old_min) * (new_max - new_min) / (old_max - old_min)
}
fn clamped_map(value: f64, old_min: f64, old_max: f64, new_min: f64, new_max: f64) -> f64 {
    let inv = (value - old_min) / (old_max - old_min);
    math::clamped_lerp_d(inv, new_min, new_max)
}
