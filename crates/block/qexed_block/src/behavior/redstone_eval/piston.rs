//! Java 26.4.1 `PistonBaseBlock` / `PistonStructureResolver` push-pull logic.
//!
//! Faithfully ports `PistonBaseBlock.isPushable` and `getNeighborSignal`
//! (including quasi-connectivity), and `PistonStructureResolver` with
//! `MAX_PUSH_DEPTH = 12`, sticky/honey separation, collision reordering and
//! branching blocks.

use crate::behavior::redstone_eval::{
    BlockPos, add, has_neighbor_signal, prop_facing, prop_u8,
};
use crate::generated::{BlockKind, BlockState, Facing, Prop, PushReaction};
use crate::traits::BlockWorldView;

/// `PistonStructureResolver.MAX_PUSH_DEPTH`.
pub const MAX_PUSH_DEPTH: usize = 12;

/// Vanilla 26.4.1 world build limits (`Level.getMinY`/`getMaxY`).
pub const DEFAULT_MIN_Y: i32 = -64;
pub const DEFAULT_MAX_Y: i32 = 320;

/// Piston event kind enqueued by `PistonBaseBlock.checkIfExtend`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PistonAction {
    /// `TRIGGER_EXTEND = 0`
    Extend,
    /// `TRIGGER_CONTRACT = 1`
    Contract,
    /// `TRIGGER_DROP = 2` (retract while head still moving)
    Drop,
}

/// Result of `PistonStructureResolver.resolve`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PistonMovePlan {
    pub extending: bool,
    pub push_direction: Facing,
    /// Blocks moved in push order (already reordered at collisions).
    pub to_push: Vec<BlockPos>,
    /// Destroyable (`POPPED`) blocks in front of the pushed line.
    pub to_destroy: Vec<BlockPos>,
}

/// `PistonBaseBlock.getNeighborSignal` (quasi-connectivity: 6 sides around
/// the piston, plus below the piston, plus 6 sides one block above).
pub fn piston_neighbor_signal<W: crate::behavior::redstone_eval::analog::AnalogBlockEntityView + ?Sized>(
    world: &W,
    pos: BlockPos,
    push_direction: Facing,
) -> bool {
    for &dir in Facing::ALL {
        if dir == push_direction || !has_neighbor_signal(world, add(pos, dir)) { continue; }
        return true;
    }
    if has_neighbor_signal(world, add(pos, Facing::Down)) { return true; }
    let above = add(pos, Facing::Up);
    for &dir in Facing::ALL {
        if dir == Facing::Down || !has_neighbor_signal(world, add(above, dir)) { continue; }
        return true;
    }
    false
}

/// `PistonBaseBlock.isPushable` with default world Y bounds.
#[inline]
pub fn is_pushable<W: BlockWorldView + ?Sized>(
    world: &W,
    pos: BlockPos,
    direction: Facing,
    allow_destroyable: bool,
    connection_direction: Facing,
) -> bool {
    is_pushable_bounds(world, pos, direction, allow_destroyable, connection_direction, DEFAULT_MIN_Y, DEFAULT_MAX_Y)
}

/// Exact `PistonBaseBlock.isPushable` including world height / border limits.
pub fn is_pushable_bounds<W: BlockWorldView + ?Sized>(
    world: &W,
    pos: BlockPos,
    direction: Facing,
    allow_destroyable: bool,
    connection_direction: Facing,
    min_y: i32,
    max_y: i32,
) -> bool {
    if pos.1 < min_y || pos.1 > max_y { return false; }
    let state = BlockState(world.get_state(pos));
    let meta = state.meta();
    if state.kind() == BlockKind::Air { return true; }
    if direction == Facing::Down && pos.1 == min_y { return false; }
    if direction == Facing::Up && pos.1 == max_y { return false; }
    if matches!(state.kind(), BlockKind::Piston | BlockKind::StickyPiston) {
        if prop_u8(state, Prop::Extended) != 0 { return false; }
    } else {
        // getDestroySpeed == -1.0F corresponds to Properties.strength(-1),
        // represented as f32::INFINITY in generated BlockMeta.
        if meta.hardness == f32::INFINITY || meta.hardness < 0.0 { return false; }
        match meta.push_reaction {
            PushReaction::Block => return false,
            PushReaction::Pop => return allow_destroyable,
            PushReaction::Push => return direction == connection_direction,
            PushReaction::PushPull | PushReaction::Ignore => {}
        }
    }
    meta.block_entity.is_none()
}

/// `PistonStructureResolver.resolve` for either extending or retracting.
pub fn resolve_piston<W: BlockWorldView + ?Sized>(
    world: &W,
    piston_pos: BlockPos,
    direction: Facing,
    extending: bool,
) -> Option<PistonMovePlan> {
    resolve_piston_bounds(world, piston_pos, direction, extending, DEFAULT_MIN_Y, DEFAULT_MAX_Y)
}

pub fn resolve_piston_bounds<W: BlockWorldView + ?Sized>(
    world: &W,
    piston_pos: BlockPos,
    direction: Facing,
    extending: bool,
    min_y: i32,
    max_y: i32,
) -> Option<PistonMovePlan> {
    let push_direction = if extending { direction } else { direction.opposite() };
    let start_pos = if extending {
        add(piston_pos, direction)
    } else {
        add(add(piston_pos, direction), direction)
    };
    let mut r = Resolver {
        world,
        piston_pos,
        push_direction,
        piston_direction: direction,
        extending,
        to_push: Vec::new(),
        to_destroy: Vec::new(),
        min_y,
        max_y,
    };
    if r.resolve(start_pos) {
        Some(PistonMovePlan {
            extending,
            push_direction,
            to_push: r.to_push,
            to_destroy: r.to_destroy,
        })
    } else {
        None
    }
}

struct Resolver<'a, W: ?Sized> {
    world: &'a W,
    piston_pos: BlockPos,
    push_direction: Facing,
    piston_direction: Facing,
    extending: bool,
    to_push: Vec<BlockPos>,
    to_destroy: Vec<BlockPos>,
    min_y: i32,
    max_y: i32,
}

impl<W: BlockWorldView + ?Sized> Resolver<'_, W> {
    #[inline]
    fn pushable(
        &self,
        pos: BlockPos,
        direction: Facing,
        allow_destroyable: bool,
        connection_direction: Facing,
    ) -> bool {
        is_pushable_bounds(
            self.world, pos, direction, allow_destroyable, connection_direction,
            self.min_y, self.max_y,
        )
    }

    fn resolve(&mut self, start_pos: BlockPos) -> bool {
        self.to_push.clear();
        self.to_destroy.clear();
        let next_state = BlockState(self.world.get_state(start_pos));
        if !self.pushable(start_pos, self.push_direction, false, self.piston_direction) {
            if self.extending && next_state.meta().push_reaction == PushReaction::Pop {
                self.to_destroy.push(start_pos);
                return true;
            }
            return false;
        }
        if !self.add_block_line(start_pos, self.push_direction) { return false; }
        let mut i = 0;
        while i < self.to_push.len() {
            let pos = self.to_push[i];
            if !is_sticky(BlockState(self.world.get_state(pos))) || self.add_branching_blocks(pos) {
                i += 1;
            } else {
                return false;
            }
        }
        true
    }

    fn add_block_line(&mut self, start: BlockPos, direction: Facing) -> bool {
        let mut next_state = BlockState(self.world.get_state(start));
        if next_state.kind() == BlockKind::Air { return true; }
        if !self.pushable(start, self.push_direction, false, direction) { return true; }
        if start == self.piston_pos || self.to_push.contains(&start) { return true; }
        let mut block_count = 1_usize;
        if block_count + self.to_push.len() > MAX_PUSH_DEPTH { return false; }
        while is_sticky(next_state) {
            let pos = offset_scaled(start, self.push_direction.opposite(), block_count as i32);
            let previous_state = next_state;
            next_state = BlockState(self.world.get_state(pos));
            if next_state.kind() == BlockKind::Air
                || !can_stick_to_each_other(previous_state, next_state)
                || !self.pushable(pos, self.push_direction, false, self.push_direction.opposite())
                || pos == self.piston_pos
            {
                break;
            }
            block_count += 1;
            if block_count + self.to_push.len() > MAX_PUSH_DEPTH { return false; }
        }
        let mut blocks_added = 0_usize;
        for i in (0..block_count).rev() {
            self.to_push.push(offset_scaled(start, self.push_direction.opposite(), i as i32));
            blocks_added += 1;
        }
        let mut i = 1_i32;
        loop {
            let pos = offset_scaled(start, self.push_direction, i);
            if let Some(collision_pos) = self.to_push.iter().position(|&p| p == pos) {
                self.reorder_list_at_collision(blocks_added, collision_pos);
                for j in 0..=collision_pos + blocks_added {
                    let block_pos = self.to_push[j];
                    if !is_sticky(BlockState(self.world.get_state(block_pos)))
                        || self.add_branching_blocks(block_pos)
                    { continue; }
                    return false;
                }
                return true;
            }
            next_state = BlockState(self.world.get_state(pos));
            if next_state.kind() == BlockKind::Air { return true; }
            if !self.pushable(pos, self.push_direction, true, self.push_direction)
                || pos == self.piston_pos
            {
                return false;
            }
            if next_state.meta().push_reaction == PushReaction::Pop {
                self.to_destroy.push(pos);
                return true;
            }
            if self.to_push.len() >= MAX_PUSH_DEPTH { return false; }
            self.to_push.push(pos);
            blocks_added += 1;
            i += 1;
        }
    }

    fn reorder_list_at_collision(&mut self, blocks_added: usize, collision_pos: usize) {
        let len = self.to_push.len();
        let head: Vec<BlockPos> = self.to_push[..collision_pos].to_vec();
        let last_line: Vec<BlockPos> = self.to_push[len - blocks_added..].to_vec();
        let collision_to_line: Vec<BlockPos> = self.to_push[collision_pos..len - blocks_added].to_vec();
        self.to_push.clear();
        self.to_push.extend(head);
        self.to_push.extend(last_line);
        self.to_push.extend(collision_to_line);
    }

    fn add_branching_blocks(&mut self, from_pos: BlockPos) -> bool {
        let from_state = BlockState(self.world.get_state(from_pos));
        for &dir in Facing::ALL {
            if axis_of(dir) == axis_of(self.push_direction) { continue; }
            let neighbor_pos = add(from_pos, dir);
            let neighbor_state = BlockState(self.world.get_state(neighbor_pos));
            if !can_stick_to_each_other(neighbor_state, from_state) { continue; }
            if !self.add_block_line(neighbor_pos, dir) { return false; }
        }
        true
    }
}

#[inline]
fn axis_of(dir: Facing) -> crate::generated::Axis {
    use crate::generated::Axis;
    match dir {
        Facing::Up | Facing::Down => Axis::Y,
        Facing::North | Facing::South => Axis::Z,
        Facing::East | Facing::West => Axis::X,
    }
}

#[inline]
fn offset_scaled(pos: BlockPos, dir: Facing, scale: i32) -> BlockPos {
    let (dx, dy, dz) = dir.offset();
    (pos.0 + dx * scale, pos.1 + dy * scale, pos.2 + dz * scale)
}

#[inline]
fn is_sticky(state: BlockState) -> bool {
    matches!(state.kind(), BlockKind::SlimeBlock | BlockKind::HoneyBlock)
}

/// `PistonStructureResolver.canStickToEachOther`: honey + slime do NOT stick.
#[inline]
pub fn can_stick_to_each_other(a: BlockState, b: BlockState) -> bool {
    use BlockKind::*;
    let (ak, bk) = (a.kind(), b.kind());
    if (ak == HoneyBlock && bk == SlimeBlock) || (ak == SlimeBlock && bk == HoneyBlock) {
        return false;
    }
    is_sticky(a) || is_sticky(b)
}

/// `PistonBaseBlock` facing helper (also valid for `PistonHead`/`MovingPiston`).
#[inline]
pub fn piston_facing(state: BlockState) -> Facing {
    prop_facing(state)
}
