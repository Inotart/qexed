//! `net.minecraft.core.Direction` and helpers (26.4.1 ordinal order).

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Down = 0,
    Up = 1,
    North = 2,
    South = 3,
    West = 4,
    East = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub fn name(self) -> &'static str {
        match self {
            Axis::X => "x",
            Axis::Y => "y",
            Axis::Z => "z",
        }
    }
}

pub const DIRECTIONS: [Direction; 6] = [
    Direction::Down,
    Direction::Up,
    Direction::North,
    Direction::South,
    Direction::West,
    Direction::East,
];

/// `Direction.Plane.HORIZONTAL` facings (`NORTH, EAST, SOUTH, WEST`).
pub const HORIZONTAL: [Direction; 4] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
];

impl Direction {
    pub fn name(self) -> &'static str {
        match self {
            Direction::Down => "down",
            Direction::Up => "up",
            Direction::North => "north",
            Direction::South => "south",
            Direction::West => "west",
            Direction::East => "east",
        }
    }

    pub fn from_name(s: &str) -> Self {
        match s.strip_prefix("minecraft:").unwrap_or(s) {
            "down" => Direction::Down,
            "up" => Direction::Up,
            "north" => Direction::North,
            "south" => Direction::South,
            "west" => Direction::West,
            "east" => Direction::East,
            _ => Direction::Up,
        }
    }

    pub fn from_index(i: usize) -> Self {
        DIRECTIONS[i % 6]
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn step_x(self) -> i32 {
        match self {
            Direction::West => -1,
            Direction::East => 1,
            _ => 0,
        }
    }

    pub fn step_y(self) -> i32 {
        match self {
            Direction::Down => -1,
            Direction::Up => 1,
            _ => 0,
        }
    }

    pub fn step_z(self) -> i32 {
        match self {
            Direction::North => -1,
            Direction::South => 1,
            _ => 0,
        }
    }

    pub fn offset(self, x: i32, y: i32, z: i32) -> (i32, i32, i32) {
        (x + self.step_x(), y + self.step_y(), z + self.step_z())
    }

    pub fn get_opposite(self) -> Self {
        match self {
            Direction::Down => Direction::Up,
            Direction::Up => Direction::Down,
            Direction::North => Direction::South,
            Direction::South => Direction::North,
            Direction::West => Direction::East,
            Direction::East => Direction::West,
        }
    }

    pub fn axis(self) -> Axis {
        match self {
            Direction::West | Direction::East => Axis::X,
            Direction::Down | Direction::Up => Axis::Y,
            Direction::North | Direction::South => Axis::Z,
        }
    }

    pub fn is_horizontal(self) -> bool {
        self.axis() != Axis::Y
    }

    pub fn clockwise_around_y(self) -> Self {
        match self {
            Direction::North => Direction::East,
            Direction::East => Direction::South,
            Direction::South => Direction::West,
            Direction::West => Direction::North,
            other => other,
        }
    }

    pub fn counter_clockwise_around_y(self) -> Self {
        match self {
            Direction::North => Direction::West,
            Direction::West => Direction::South,
            Direction::South => Direction::East,
            Direction::East => Direction::North,
            other => other,
        }
    }

    pub fn get_random(r: &mut crate::noise::random::WorldgenRandom) -> Self {
        DIRECTIONS[r.next_int_bound(6) as usize]
    }

    /// `Direction.getHorizontal(random)`.
    pub fn get_random_horizontal(r: &mut crate::noise::random::WorldgenRandom) -> Self {
        HORIZONTAL[r.next_int_bound(4) as usize]
    }

    /// Approximate nearest direction (`Direction.getApproximateNearest`).
    pub fn approx_nearest(dx: f64, dy: f64, dz: f64) -> Self {
        Self::approx_nearest_f32(dx as f32, dy as f32, dz as f32)
    }

    pub fn approx_nearest_f32(dx: f32, dy: f32, dz: f32) -> Self {
        let mut result = Direction::North;
        let mut highest_dot = f32::NEG_INFINITY;
        for direction in DIRECTIONS {
            let dot = dx * (direction.step_x() as f32)
                + dy * (direction.step_y() as f32)
                + dz * (direction.step_z() as f32);
            if dot > highest_dot {
                highest_dot = dot;
                result = direction;
            }
        }
        result
    }

    /// `Direction.getNearest(x, y, z, orElse)`.
    pub fn get_nearest(x: i32, y: i32, z: i32, or_else: Direction) -> Self {
        let (ax, ay, az) = (x.abs(), y.abs(), z.abs());
        if ax > az && ax > ay {
            if x < 0 {
                Direction::West
            } else {
                Direction::East
            }
        } else if az > ax && az > ay {
            if z < 0 {
                Direction::North
            } else {
                Direction::South
            }
        } else if ay > ax && ay > az {
            if y < 0 {
                Direction::Down
            } else {
                Direction::Up
            }
        } else {
            or_else
        }
    }
}
