// GENERATED FILE — DO NOT EDIT.
// Regenerate with: python crates/block/qexed_block/tools/gen_blocks.py --apply
// Sources: registry_779.gz + joined-26.4.1.jar (protocol 779).

#![allow(clippy::large_const_arrays)]

#![allow(clippy::match_same_arms)]

/// 26.4.1 block state property names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Prop {
    Age,
    Attached,
    Attachment,
    Axis,
    Berries,
    Bites,
    Bloom,
    Bottom,
    CanSummon,
    Candles,
    Charges,
    Conditional,
    CopperGolemPose,
    Cracked,
    Crafting,
    CreakingHeartState,
    Delay,
    Disarmed,
    Distance,
    Down,
    Drag,
    Dusted,
    East,
    Eggs,
    Enabled,
    Extended,
    Eye,
    Face,
    Facing,
    FlowerAmount,
    Half,
    Hanging,
    HasBook,
    HasBottle0,
    HasBottle1,
    HasBottle2,
    HasRecord,
    Hatch,
    Hinge,
    HoneyLevel,
    Hydration,
    InWall,
    Instrument,
    Inverted,
    Layers,
    Leaves,
    Level,
    Lit,
    Locked,
    Mode,
    Moisture,
    Natural,
    North,
    Note,
    Occupied,
    Ominous,
    Open,
    Orientation,
    Part,
    Persistent,
    Pickles,
    PlaylistMode,
    PotentSulfurState,
    Power,
    Powered,
    Rotation,
    SculkSensorPhase,
    SegmentAmount,
    Shape,
    Short,
    Shrieking,
    SideChain,
    SignalFire,
    Slot0Occupied,
    Slot1Occupied,
    Slot2Occupied,
    Slot3Occupied,
    Slot4Occupied,
    Slot5Occupied,
    Snowy,
    South,
    Stage,
    Thickness,
    Tilt,
    Tip,
    TrialSpawnerState,
    Triggered,
    Type,
    Unstable,
    Up,
    VaultState,
    VerticalDirection,
    Waterlogged,
    West,
}

impl Prop {
    pub const ALL: &'static [Prop] = &[
        Prop::Age, Prop::Attached, Prop::Attachment, Prop::Axis, Prop::Berries, Prop::Bites, Prop::Bloom, Prop::Bottom, Prop::CanSummon, Prop::Candles, Prop::Charges, Prop::Conditional, Prop::CopperGolemPose, Prop::Cracked, Prop::Crafting, Prop::CreakingHeartState, Prop::Delay, Prop::Disarmed, Prop::Distance, Prop::Down, Prop::Drag, Prop::Dusted, Prop::East, Prop::Eggs, Prop::Enabled, Prop::Extended, Prop::Eye, Prop::Face, Prop::Facing, Prop::FlowerAmount, Prop::Half, Prop::Hanging, Prop::HasBook, Prop::HasBottle0, Prop::HasBottle1, Prop::HasBottle2, Prop::HasRecord, Prop::Hatch, Prop::Hinge, Prop::HoneyLevel, Prop::Hydration, Prop::InWall, Prop::Instrument, Prop::Inverted, Prop::Layers, Prop::Leaves, Prop::Level, Prop::Lit, Prop::Locked, Prop::Mode, Prop::Moisture, Prop::Natural, Prop::North, Prop::Note, Prop::Occupied, Prop::Ominous, Prop::Open, Prop::Orientation, Prop::Part, Prop::Persistent, Prop::Pickles, Prop::PlaylistMode, Prop::PotentSulfurState, Prop::Power, Prop::Powered, Prop::Rotation, Prop::SculkSensorPhase, Prop::SegmentAmount, Prop::Shape, Prop::Short, Prop::Shrieking, Prop::SideChain, Prop::SignalFire, Prop::Slot0Occupied, Prop::Slot1Occupied, Prop::Slot2Occupied, Prop::Slot3Occupied, Prop::Slot4Occupied, Prop::Slot5Occupied, Prop::Snowy, Prop::South, Prop::Stage, Prop::Thickness, Prop::Tilt, Prop::Tip, Prop::TrialSpawnerState, Prop::Triggered, Prop::Type, Prop::Unstable, Prop::Up, Prop::VaultState, Prop::VerticalDirection, Prop::Waterlogged, Prop::West,
    ];
    pub const fn as_str(self) -> &'static str {
        match self {
            Prop::Age => "age",
            Prop::Attached => "attached",
            Prop::Attachment => "attachment",
            Prop::Axis => "axis",
            Prop::Berries => "berries",
            Prop::Bites => "bites",
            Prop::Bloom => "bloom",
            Prop::Bottom => "bottom",
            Prop::CanSummon => "can_summon",
            Prop::Candles => "candles",
            Prop::Charges => "charges",
            Prop::Conditional => "conditional",
            Prop::CopperGolemPose => "copper_golem_pose",
            Prop::Cracked => "cracked",
            Prop::Crafting => "crafting",
            Prop::CreakingHeartState => "creaking_heart_state",
            Prop::Delay => "delay",
            Prop::Disarmed => "disarmed",
            Prop::Distance => "distance",
            Prop::Down => "down",
            Prop::Drag => "drag",
            Prop::Dusted => "dusted",
            Prop::East => "east",
            Prop::Eggs => "eggs",
            Prop::Enabled => "enabled",
            Prop::Extended => "extended",
            Prop::Eye => "eye",
            Prop::Face => "face",
            Prop::Facing => "facing",
            Prop::FlowerAmount => "flower_amount",
            Prop::Half => "half",
            Prop::Hanging => "hanging",
            Prop::HasBook => "has_book",
            Prop::HasBottle0 => "has_bottle_0",
            Prop::HasBottle1 => "has_bottle_1",
            Prop::HasBottle2 => "has_bottle_2",
            Prop::HasRecord => "has_record",
            Prop::Hatch => "hatch",
            Prop::Hinge => "hinge",
            Prop::HoneyLevel => "honey_level",
            Prop::Hydration => "hydration",
            Prop::InWall => "in_wall",
            Prop::Instrument => "instrument",
            Prop::Inverted => "inverted",
            Prop::Layers => "layers",
            Prop::Leaves => "leaves",
            Prop::Level => "level",
            Prop::Lit => "lit",
            Prop::Locked => "locked",
            Prop::Mode => "mode",
            Prop::Moisture => "moisture",
            Prop::Natural => "natural",
            Prop::North => "north",
            Prop::Note => "note",
            Prop::Occupied => "occupied",
            Prop::Ominous => "ominous",
            Prop::Open => "open",
            Prop::Orientation => "orientation",
            Prop::Part => "part",
            Prop::Persistent => "persistent",
            Prop::Pickles => "pickles",
            Prop::PlaylistMode => "playlist_mode",
            Prop::PotentSulfurState => "potent_sulfur_state",
            Prop::Power => "power",
            Prop::Powered => "powered",
            Prop::Rotation => "rotation",
            Prop::SculkSensorPhase => "sculk_sensor_phase",
            Prop::SegmentAmount => "segment_amount",
            Prop::Shape => "shape",
            Prop::Short => "short",
            Prop::Shrieking => "shrieking",
            Prop::SideChain => "side_chain",
            Prop::SignalFire => "signal_fire",
            Prop::Slot0Occupied => "slot_0_occupied",
            Prop::Slot1Occupied => "slot_1_occupied",
            Prop::Slot2Occupied => "slot_2_occupied",
            Prop::Slot3Occupied => "slot_3_occupied",
            Prop::Slot4Occupied => "slot_4_occupied",
            Prop::Slot5Occupied => "slot_5_occupied",
            Prop::Snowy => "snowy",
            Prop::South => "south",
            Prop::Stage => "stage",
            Prop::Thickness => "thickness",
            Prop::Tilt => "tilt",
            Prop::Tip => "tip",
            Prop::TrialSpawnerState => "trial_spawner_state",
            Prop::Triggered => "triggered",
            Prop::Type => "type",
            Prop::Unstable => "unstable",
            Prop::Up => "up",
            Prop::VaultState => "vault_state",
            Prop::VerticalDirection => "vertical_direction",
            Prop::Waterlogged => "waterlogged",
            Prop::West => "west",
        }
    }
}

/// All property values observed in 26.4.1 state names.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Value {
    V0,
    V1,
    V10,
    V11,
    V12,
    V13,
    V14,
    V15,
    V16,
    V17,
    V18,
    V19,
    V2,
    V20,
    V21,
    V22,
    V23,
    V24,
    V25,
    V3,
    V4,
    V5,
    V6,
    V7,
    V8,
    V9,
    Accept,
    Active,
    AscendingEast,
    AscendingNorth,
    AscendingSouth,
    AscendingWest,
    Awake,
    Banjo,
    Base,
    Basedrum,
    Bass,
    Bell,
    Bit,
    Bottom,
    Ceiling,
    Center,
    Chime,
    Compare,
    Continuous,
    Cooldown,
    Corner,
    CowBell,
    Creeper,
    CustomHead,
    Data,
    Didgeridoo,
    Dormant,
    Double,
    DoubleWall,
    Down,
    DownEast,
    DownNorth,
    DownSouth,
    DownWest,
    Dragon,
    Dry,
    East,
    EastUp,
    EastWest,
    Ejecting,
    EjectingReward,
    Erupting,
    Fail,
    False,
    Floor,
    Flute,
    Foot,
    Frustum,
    Full,
    Guitar,
    Harp,
    Hat,
    Head,
    Inactive,
    InnerLeft,
    InnerRight,
    IronXylophone,
    Large,
    Left,
    Load,
    Log,
    Low,
    Lower,
    Middle,
    None,
    Normal,
    North,
    NorthEast,
    NorthSouth,
    NorthUp,
    NorthWest,
    OuterLeft,
    OuterRight,
    Partial,
    Piglin,
    Pling,
    Right,
    Running,
    Save,
    Side,
    Single,
    SingleWall,
    Sitting,
    Skeleton,
    Small,
    Snare,
    South,
    SouthEast,
    SouthUp,
    SouthWest,
    Standing,
    Star,
    Start,
    Sticky,
    Straight,
    Subtract,
    Tall,
    Tip,
    TipMerge,
    Top,
    True,
    Trumpet,
    TrumpetExposed,
    TrumpetOxidized,
    TrumpetWeathered,
    Unconnected,
    Unlocking,
    Unstable,
    Up,
    UpEast,
    UpNorth,
    UpSouth,
    UpWest,
    Upper,
    Uprooted,
    WaitingForPlayers,
    WaitingForRewardEjection,
    Wall,
    West,
    WestUp,
    Wet,
    WitherSkeleton,
    X,
    Xylophone,
    Y,
    Z,
    Zombie,
    Invalid,
}

impl Value {
    pub const fn as_str(self) -> &'static str {
        match self {
            Value::V0 => "0",
            Value::V1 => "1",
            Value::V10 => "10",
            Value::V11 => "11",
            Value::V12 => "12",
            Value::V13 => "13",
            Value::V14 => "14",
            Value::V15 => "15",
            Value::V16 => "16",
            Value::V17 => "17",
            Value::V18 => "18",
            Value::V19 => "19",
            Value::V2 => "2",
            Value::V20 => "20",
            Value::V21 => "21",
            Value::V22 => "22",
            Value::V23 => "23",
            Value::V24 => "24",
            Value::V25 => "25",
            Value::V3 => "3",
            Value::V4 => "4",
            Value::V5 => "5",
            Value::V6 => "6",
            Value::V7 => "7",
            Value::V8 => "8",
            Value::V9 => "9",
            Value::Accept => "accept",
            Value::Active => "active",
            Value::AscendingEast => "ascending_east",
            Value::AscendingNorth => "ascending_north",
            Value::AscendingSouth => "ascending_south",
            Value::AscendingWest => "ascending_west",
            Value::Awake => "awake",
            Value::Banjo => "banjo",
            Value::Base => "base",
            Value::Basedrum => "basedrum",
            Value::Bass => "bass",
            Value::Bell => "bell",
            Value::Bit => "bit",
            Value::Bottom => "bottom",
            Value::Ceiling => "ceiling",
            Value::Center => "center",
            Value::Chime => "chime",
            Value::Compare => "compare",
            Value::Continuous => "continuous",
            Value::Cooldown => "cooldown",
            Value::Corner => "corner",
            Value::CowBell => "cow_bell",
            Value::Creeper => "creeper",
            Value::CustomHead => "custom_head",
            Value::Data => "data",
            Value::Didgeridoo => "didgeridoo",
            Value::Dormant => "dormant",
            Value::Double => "double",
            Value::DoubleWall => "double_wall",
            Value::Down => "down",
            Value::DownEast => "down_east",
            Value::DownNorth => "down_north",
            Value::DownSouth => "down_south",
            Value::DownWest => "down_west",
            Value::Dragon => "dragon",
            Value::Dry => "dry",
            Value::East => "east",
            Value::EastUp => "east_up",
            Value::EastWest => "east_west",
            Value::Ejecting => "ejecting",
            Value::EjectingReward => "ejecting_reward",
            Value::Erupting => "erupting",
            Value::Fail => "fail",
            Value::False => "false",
            Value::Floor => "floor",
            Value::Flute => "flute",
            Value::Foot => "foot",
            Value::Frustum => "frustum",
            Value::Full => "full",
            Value::Guitar => "guitar",
            Value::Harp => "harp",
            Value::Hat => "hat",
            Value::Head => "head",
            Value::Inactive => "inactive",
            Value::InnerLeft => "inner_left",
            Value::InnerRight => "inner_right",
            Value::IronXylophone => "iron_xylophone",
            Value::Large => "large",
            Value::Left => "left",
            Value::Load => "load",
            Value::Log => "log",
            Value::Low => "low",
            Value::Lower => "lower",
            Value::Middle => "middle",
            Value::None => "none",
            Value::Normal => "normal",
            Value::North => "north",
            Value::NorthEast => "north_east",
            Value::NorthSouth => "north_south",
            Value::NorthUp => "north_up",
            Value::NorthWest => "north_west",
            Value::OuterLeft => "outer_left",
            Value::OuterRight => "outer_right",
            Value::Partial => "partial",
            Value::Piglin => "piglin",
            Value::Pling => "pling",
            Value::Right => "right",
            Value::Running => "running",
            Value::Save => "save",
            Value::Side => "side",
            Value::Single => "single",
            Value::SingleWall => "single_wall",
            Value::Sitting => "sitting",
            Value::Skeleton => "skeleton",
            Value::Small => "small",
            Value::Snare => "snare",
            Value::South => "south",
            Value::SouthEast => "south_east",
            Value::SouthUp => "south_up",
            Value::SouthWest => "south_west",
            Value::Standing => "standing",
            Value::Star => "star",
            Value::Start => "start",
            Value::Sticky => "sticky",
            Value::Straight => "straight",
            Value::Subtract => "subtract",
            Value::Tall => "tall",
            Value::Tip => "tip",
            Value::TipMerge => "tip_merge",
            Value::Top => "top",
            Value::True => "true",
            Value::Trumpet => "trumpet",
            Value::TrumpetExposed => "trumpet_exposed",
            Value::TrumpetOxidized => "trumpet_oxidized",
            Value::TrumpetWeathered => "trumpet_weathered",
            Value::Unconnected => "unconnected",
            Value::Unlocking => "unlocking",
            Value::Unstable => "unstable",
            Value::Up => "up",
            Value::UpEast => "up_east",
            Value::UpNorth => "up_north",
            Value::UpSouth => "up_south",
            Value::UpWest => "up_west",
            Value::Upper => "upper",
            Value::Uprooted => "uprooted",
            Value::WaitingForPlayers => "waiting_for_players",
            Value::WaitingForRewardEjection => "waiting_for_reward_ejection",
            Value::Wall => "wall",
            Value::West => "west",
            Value::WestUp => "west_up",
            Value::Wet => "wet",
            Value::WitherSkeleton => "wither_skeleton",
            Value::X => "x",
            Value::Xylophone => "xylophone",
            Value::Y => "y",
            Value::Z => "z",
            Value::Zombie => "zombie",
            Value::Invalid => "<invalid>",
        }
    }
    pub const fn as_u8(self) -> Option<u8> {
        match self {
            Value::V0 => Some(0),
            Value::V1 => Some(1),
            Value::V10 => Some(10),
            Value::V11 => Some(11),
            Value::V12 => Some(12),
            Value::V13 => Some(13),
            Value::V14 => Some(14),
            Value::V15 => Some(15),
            Value::V16 => Some(16),
            Value::V17 => Some(17),
            Value::V18 => Some(18),
            Value::V19 => Some(19),
            Value::V2 => Some(2),
            Value::V20 => Some(20),
            Value::V21 => Some(21),
            Value::V22 => Some(22),
            Value::V23 => Some(23),
            Value::V24 => Some(24),
            Value::V25 => Some(25),
            Value::V3 => Some(3),
            Value::V4 => Some(4),
            Value::V5 => Some(5),
            Value::V6 => Some(6),
            Value::V7 => Some(7),
            Value::V8 => Some(8),
            Value::V9 => Some(9),
            _ => None,
        }
    }
}

pub const fn bool_to_value(b: bool) -> Value {
    if b { Value::True } else { Value::False }
}

pub const fn int_to_value(n: u8) -> Value {
    match n {
        0 => Value::V0,
        1 => Value::V1,
        10 => Value::V10,
        11 => Value::V11,
        12 => Value::V12,
        13 => Value::V13,
        14 => Value::V14,
        15 => Value::V15,
        16 => Value::V16,
        17 => Value::V17,
        18 => Value::V18,
        19 => Value::V19,
        2 => Value::V2,
        20 => Value::V20,
        21 => Value::V21,
        22 => Value::V22,
        23 => Value::V23,
        24 => Value::V24,
        25 => Value::V25,
        3 => Value::V3,
        4 => Value::V4,
        5 => Value::V5,
        6 => Value::V6,
        7 => Value::V7,
        8 => Value::V8,
        9 => Value::V9,
        _ => Value::Invalid,
    }
}

pub const fn value_from_u8(raw: u8) -> Option<Value> {
    match raw {
        0 => Some(Value::V0),
        1 => Some(Value::V1),
        2 => Some(Value::V10),
        3 => Some(Value::V11),
        4 => Some(Value::V12),
        5 => Some(Value::V13),
        6 => Some(Value::V14),
        7 => Some(Value::V15),
        8 => Some(Value::V16),
        9 => Some(Value::V17),
        10 => Some(Value::V18),
        11 => Some(Value::V19),
        12 => Some(Value::V2),
        13 => Some(Value::V20),
        14 => Some(Value::V21),
        15 => Some(Value::V22),
        16 => Some(Value::V23),
        17 => Some(Value::V24),
        18 => Some(Value::V25),
        19 => Some(Value::V3),
        20 => Some(Value::V4),
        21 => Some(Value::V5),
        22 => Some(Value::V6),
        23 => Some(Value::V7),
        24 => Some(Value::V8),
        25 => Some(Value::V9),
        26 => Some(Value::Accept),
        27 => Some(Value::Active),
        28 => Some(Value::AscendingEast),
        29 => Some(Value::AscendingNorth),
        30 => Some(Value::AscendingSouth),
        31 => Some(Value::AscendingWest),
        32 => Some(Value::Awake),
        33 => Some(Value::Banjo),
        34 => Some(Value::Base),
        35 => Some(Value::Basedrum),
        36 => Some(Value::Bass),
        37 => Some(Value::Bell),
        38 => Some(Value::Bit),
        39 => Some(Value::Bottom),
        40 => Some(Value::Ceiling),
        41 => Some(Value::Center),
        42 => Some(Value::Chime),
        43 => Some(Value::Compare),
        44 => Some(Value::Continuous),
        45 => Some(Value::Cooldown),
        46 => Some(Value::Corner),
        47 => Some(Value::CowBell),
        48 => Some(Value::Creeper),
        49 => Some(Value::CustomHead),
        50 => Some(Value::Data),
        51 => Some(Value::Didgeridoo),
        52 => Some(Value::Dormant),
        53 => Some(Value::Double),
        54 => Some(Value::DoubleWall),
        55 => Some(Value::Down),
        56 => Some(Value::DownEast),
        57 => Some(Value::DownNorth),
        58 => Some(Value::DownSouth),
        59 => Some(Value::DownWest),
        60 => Some(Value::Dragon),
        61 => Some(Value::Dry),
        62 => Some(Value::East),
        63 => Some(Value::EastUp),
        64 => Some(Value::EastWest),
        65 => Some(Value::Ejecting),
        66 => Some(Value::EjectingReward),
        67 => Some(Value::Erupting),
        68 => Some(Value::Fail),
        69 => Some(Value::False),
        70 => Some(Value::Floor),
        71 => Some(Value::Flute),
        72 => Some(Value::Foot),
        73 => Some(Value::Frustum),
        74 => Some(Value::Full),
        75 => Some(Value::Guitar),
        76 => Some(Value::Harp),
        77 => Some(Value::Hat),
        78 => Some(Value::Head),
        79 => Some(Value::Inactive),
        80 => Some(Value::InnerLeft),
        81 => Some(Value::InnerRight),
        82 => Some(Value::IronXylophone),
        83 => Some(Value::Large),
        84 => Some(Value::Left),
        85 => Some(Value::Load),
        86 => Some(Value::Log),
        87 => Some(Value::Low),
        88 => Some(Value::Lower),
        89 => Some(Value::Middle),
        90 => Some(Value::None),
        91 => Some(Value::Normal),
        92 => Some(Value::North),
        93 => Some(Value::NorthEast),
        94 => Some(Value::NorthSouth),
        95 => Some(Value::NorthUp),
        96 => Some(Value::NorthWest),
        97 => Some(Value::OuterLeft),
        98 => Some(Value::OuterRight),
        99 => Some(Value::Partial),
        100 => Some(Value::Piglin),
        101 => Some(Value::Pling),
        102 => Some(Value::Right),
        103 => Some(Value::Running),
        104 => Some(Value::Save),
        105 => Some(Value::Side),
        106 => Some(Value::Single),
        107 => Some(Value::SingleWall),
        108 => Some(Value::Sitting),
        109 => Some(Value::Skeleton),
        110 => Some(Value::Small),
        111 => Some(Value::Snare),
        112 => Some(Value::South),
        113 => Some(Value::SouthEast),
        114 => Some(Value::SouthUp),
        115 => Some(Value::SouthWest),
        116 => Some(Value::Standing),
        117 => Some(Value::Star),
        118 => Some(Value::Start),
        119 => Some(Value::Sticky),
        120 => Some(Value::Straight),
        121 => Some(Value::Subtract),
        122 => Some(Value::Tall),
        123 => Some(Value::Tip),
        124 => Some(Value::TipMerge),
        125 => Some(Value::Top),
        126 => Some(Value::True),
        127 => Some(Value::Trumpet),
        128 => Some(Value::TrumpetExposed),
        129 => Some(Value::TrumpetOxidized),
        130 => Some(Value::TrumpetWeathered),
        131 => Some(Value::Unconnected),
        132 => Some(Value::Unlocking),
        133 => Some(Value::Unstable),
        134 => Some(Value::Up),
        135 => Some(Value::UpEast),
        136 => Some(Value::UpNorth),
        137 => Some(Value::UpSouth),
        138 => Some(Value::UpWest),
        139 => Some(Value::Upper),
        140 => Some(Value::Uprooted),
        141 => Some(Value::WaitingForPlayers),
        142 => Some(Value::WaitingForRewardEjection),
        143 => Some(Value::Wall),
        144 => Some(Value::West),
        145 => Some(Value::WestUp),
        146 => Some(Value::Wet),
        147 => Some(Value::WitherSkeleton),
        148 => Some(Value::X),
        149 => Some(Value::Xylophone),
        150 => Some(Value::Y),
        151 => Some(Value::Z),
        152 => Some(Value::Zombie),
        _ => None,
    }
}

/// Typed 26.4.1 property enum `Facing`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Facing {
    Down,
    Up,
    North,
    South,
    West,
    East,
}
impl Facing {
    pub const ALL: &'static [Self] = &[Self::Down, Self::Up, Self::North, Self::South, Self::West, Self::East];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Down => "down",
            Self::Up => "up",
            Self::North => "north",
            Self::South => "south",
            Self::West => "west",
            Self::East => "east",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Down => Value::Down,
            Self::Up => Value::Up,
            Self::North => Value::North,
            Self::South => Value::South,
            Self::West => Value::West,
            Self::East => Value::East,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Down => Some(Self::Down),
            Value::Up => Some(Self::Up),
            Value::North => Some(Self::North),
            Value::South => Some(Self::South),
            Value::West => Some(Self::West),
            Value::East => Some(Self::East),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `WireSide`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum WireSide {
    None,
    Up,
    Side,
}
impl WireSide {
    pub const ALL: &'static [Self] = &[Self::None, Self::Up, Self::Side];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Up => "up",
            Self::Side => "side",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::None => Value::None,
            Self::Up => Value::Up,
            Self::Side => Value::Side,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::None => Some(Self::None),
            Value::Up => Some(Self::Up),
            Value::Side => Some(Self::Side),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `WallConnection`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum WallConnection {
    False,
    True,
    None,
    Low,
    Tall,
    Side,
    Up,
}
impl WallConnection {
    pub const ALL: &'static [Self] = &[Self::False, Self::True, Self::None, Self::Low, Self::Tall, Self::Side, Self::Up];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::False => "false",
            Self::True => "true",
            Self::None => "none",
            Self::Low => "low",
            Self::Tall => "tall",
            Self::Side => "side",
            Self::Up => "up",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::False => Value::False,
            Self::True => Value::True,
            Self::None => Value::None,
            Self::Low => Value::Low,
            Self::Tall => Value::Tall,
            Self::Side => Value::Side,
            Self::Up => Value::Up,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::False => Some(Self::False),
            Value::True => Some(Self::True),
            Value::None => Some(Self::None),
            Value::Low => Some(Self::Low),
            Value::Tall => Some(Self::Tall),
            Value::Side => Some(Self::Side),
            Value::Up => Some(Self::Up),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `WallHeight`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum WallHeight {
    Low,
    Tall,
}
impl WallHeight {
    pub const ALL: &'static [Self] = &[Self::Low, Self::Tall];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Tall => "tall",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Low => Value::Low,
            Self::Tall => Value::Tall,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Low => Some(Self::Low),
            Value::Tall => Some(Self::Tall),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `Half`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Half {
    Bottom,
    Top,
    Lower,
    Upper,
}
impl Half {
    pub const ALL: &'static [Self] = &[Self::Bottom, Self::Top, Self::Lower, Self::Upper];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Top => "top",
            Self::Lower => "lower",
            Self::Upper => "upper",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Bottom => Value::Bottom,
            Self::Top => Value::Top,
            Self::Lower => Value::Lower,
            Self::Upper => Value::Upper,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Bottom => Some(Self::Bottom),
            Value::Top => Some(Self::Top),
            Value::Lower => Some(Self::Lower),
            Value::Upper => Some(Self::Upper),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `Hinge`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Hinge {
    Left,
    Right,
}
impl Hinge {
    pub const ALL: &'static [Self] = &[Self::Left, Self::Right];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Left => Value::Left,
            Self::Right => Value::Right,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Left => Some(Self::Left),
            Value::Right => Some(Self::Right),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `Delay`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Delay {
    D1,
    D2,
    D3,
    D4,
}
impl Delay {
    pub const ALL: &'static [Self] = &[Self::D1, Self::D2, Self::D3, Self::D4];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::D1 => "1",
            Self::D2 => "2",
            Self::D3 => "3",
            Self::D4 => "4",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::D1 => Value::V1,
            Self::D2 => Value::V2,
            Self::D3 => Value::V3,
            Self::D4 => Value::V4,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::V1 => Some(Self::D1),
            Value::V2 => Some(Self::D2),
            Value::V3 => Some(Self::D3),
            Value::V4 => Some(Self::D4),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `Axis`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Axis {
    X,
    Y,
    Z,
}
impl Axis {
    pub const ALL: &'static [Self] = &[Self::X, Self::Y, Self::Z];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::X => Value::X,
            Self::Y => Value::Y,
            Self::Z => Value::Z,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::X => Some(Self::X),
            Value::Y => Some(Self::Y),
            Value::Z => Some(Self::Z),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `Face`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Face {
    Floor,
    Wall,
    Ceiling,
}
impl Face {
    pub const ALL: &'static [Self] = &[Self::Floor, Self::Wall, Self::Ceiling];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Floor => "floor",
            Self::Wall => "wall",
            Self::Ceiling => "ceiling",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Floor => Value::Floor,
            Self::Wall => Value::Wall,
            Self::Ceiling => Value::Ceiling,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Floor => Some(Self::Floor),
            Value::Wall => Some(Self::Wall),
            Value::Ceiling => Some(Self::Ceiling),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `StairShape`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum StairShape {
    Straight,
    InnerLeft,
    InnerRight,
    OuterLeft,
    OuterRight,
}
impl StairShape {
    pub const ALL: &'static [Self] = &[Self::Straight, Self::InnerLeft, Self::InnerRight, Self::OuterLeft, Self::OuterRight];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Straight => "straight",
            Self::InnerLeft => "inner_left",
            Self::InnerRight => "inner_right",
            Self::OuterLeft => "outer_left",
            Self::OuterRight => "outer_right",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Straight => Value::Straight,
            Self::InnerLeft => Value::InnerLeft,
            Self::InnerRight => Value::InnerRight,
            Self::OuterLeft => Value::OuterLeft,
            Self::OuterRight => Value::OuterRight,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Straight => Some(Self::Straight),
            Value::InnerLeft => Some(Self::InnerLeft),
            Value::InnerRight => Some(Self::InnerRight),
            Value::OuterLeft => Some(Self::OuterLeft),
            Value::OuterRight => Some(Self::OuterRight),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `SlabType`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum SlabType {
    Bottom,
    Top,
    Double,
}
impl SlabType {
    pub const ALL: &'static [Self] = &[Self::Bottom, Self::Top, Self::Double];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Bottom => "bottom",
            Self::Top => "top",
            Self::Double => "double",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Bottom => Value::Bottom,
            Self::Top => Value::Top,
            Self::Double => Value::Double,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Bottom => Some(Self::Bottom),
            Value::Top => Some(Self::Top),
            Value::Double => Some(Self::Double),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `ComparatorMode`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum ComparatorMode {
    Compare,
    Subtract,
}
impl ComparatorMode {
    pub const ALL: &'static [Self] = &[Self::Compare, Self::Subtract];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Compare => "compare",
            Self::Subtract => "subtract",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Compare => Value::Compare,
            Self::Subtract => Value::Subtract,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Compare => Some(Self::Compare),
            Value::Subtract => Some(Self::Subtract),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `Attachment`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Attachment {
    Floor,
    Ceiling,
    SingleWall,
    DoubleWall,
}
impl Attachment {
    pub const ALL: &'static [Self] = &[Self::Floor, Self::Ceiling, Self::SingleWall, Self::DoubleWall];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Floor => "floor",
            Self::Ceiling => "ceiling",
            Self::SingleWall => "single_wall",
            Self::DoubleWall => "double_wall",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Floor => Value::Floor,
            Self::Ceiling => Value::Ceiling,
            Self::SingleWall => Value::SingleWall,
            Self::DoubleWall => Value::DoubleWall,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Floor => Some(Self::Floor),
            Value::Ceiling => Some(Self::Ceiling),
            Value::SingleWall => Some(Self::SingleWall),
            Value::DoubleWall => Some(Self::DoubleWall),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `VerticalDirection`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum VerticalDirection {
    Up,
    Down,
}
impl VerticalDirection {
    pub const ALL: &'static [Self] = &[Self::Up, Self::Down];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Up => Value::Up,
            Self::Down => Value::Down,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Up => Some(Self::Up),
            Value::Down => Some(Self::Down),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `Part`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Part {
    Head,
    Foot,
}
impl Part {
    pub const ALL: &'static [Self] = &[Self::Head, Self::Foot];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Head => "head",
            Self::Foot => "foot",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Head => Value::Head,
            Self::Foot => Value::Foot,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Head => Some(Self::Head),
            Value::Foot => Some(Self::Foot),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `Orientation`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum Orientation {
    DownEast,
    DownNorth,
    DownSouth,
    DownWest,
    EastUp,
    NorthUp,
    SouthUp,
    WestUp,
    UpEast,
    UpNorth,
    UpSouth,
    UpWest,
}
impl Orientation {
    pub const ALL: &'static [Self] = &[Self::DownEast, Self::DownNorth, Self::DownSouth, Self::DownWest, Self::EastUp, Self::NorthUp, Self::SouthUp, Self::WestUp, Self::UpEast, Self::UpNorth, Self::UpSouth, Self::UpWest];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DownEast => "down_east",
            Self::DownNorth => "down_north",
            Self::DownSouth => "down_south",
            Self::DownWest => "down_west",
            Self::EastUp => "east_up",
            Self::NorthUp => "north_up",
            Self::SouthUp => "south_up",
            Self::WestUp => "west_up",
            Self::UpEast => "up_east",
            Self::UpNorth => "up_north",
            Self::UpSouth => "up_south",
            Self::UpWest => "up_west",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::DownEast => Value::DownEast,
            Self::DownNorth => Value::DownNorth,
            Self::DownSouth => Value::DownSouth,
            Self::DownWest => Value::DownWest,
            Self::EastUp => Value::EastUp,
            Self::NorthUp => Value::NorthUp,
            Self::SouthUp => Value::SouthUp,
            Self::WestUp => Value::WestUp,
            Self::UpEast => Value::UpEast,
            Self::UpNorth => Value::UpNorth,
            Self::UpSouth => Value::UpSouth,
            Self::UpWest => Value::UpWest,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::DownEast => Some(Self::DownEast),
            Value::DownNorth => Some(Self::DownNorth),
            Value::DownSouth => Some(Self::DownSouth),
            Value::DownWest => Some(Self::DownWest),
            Value::EastUp => Some(Self::EastUp),
            Value::NorthUp => Some(Self::NorthUp),
            Value::SouthUp => Some(Self::SouthUp),
            Value::WestUp => Some(Self::WestUp),
            Value::UpEast => Some(Self::UpEast),
            Value::UpNorth => Some(Self::UpNorth),
            Value::UpSouth => Some(Self::UpSouth),
            Value::UpWest => Some(Self::UpWest),
            _ => None,
        }
    }
}

/// Typed 26.4.1 property enum `NoteInstrument`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
#[repr(u8)]
pub enum NoteInstrument {
    Banjo,
    Basedrum,
    Bass,
    Bell,
    Bit,
    Chime,
    CowBell,
    Creeper,
    CustomHead,
    Didgeridoo,
    Dragon,
    Flute,
    Guitar,
    Harp,
    Hat,
    IronXylophone,
    Piglin,
    Pling,
    Skeleton,
    Snare,
    Trumpet,
    TrumpetExposed,
    TrumpetOxidized,
    TrumpetWeathered,
    WitherSkeleton,
    Xylophone,
    Zombie,
}
impl NoteInstrument {
    pub const ALL: &'static [Self] = &[Self::Banjo, Self::Basedrum, Self::Bass, Self::Bell, Self::Bit, Self::Chime, Self::CowBell, Self::Creeper, Self::CustomHead, Self::Didgeridoo, Self::Dragon, Self::Flute, Self::Guitar, Self::Harp, Self::Hat, Self::IronXylophone, Self::Piglin, Self::Pling, Self::Skeleton, Self::Snare, Self::Trumpet, Self::TrumpetExposed, Self::TrumpetOxidized, Self::TrumpetWeathered, Self::WitherSkeleton, Self::Xylophone, Self::Zombie];
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Banjo => "banjo",
            Self::Basedrum => "basedrum",
            Self::Bass => "bass",
            Self::Bell => "bell",
            Self::Bit => "bit",
            Self::Chime => "chime",
            Self::CowBell => "cow_bell",
            Self::Creeper => "creeper",
            Self::CustomHead => "custom_head",
            Self::Didgeridoo => "didgeridoo",
            Self::Dragon => "dragon",
            Self::Flute => "flute",
            Self::Guitar => "guitar",
            Self::Harp => "harp",
            Self::Hat => "hat",
            Self::IronXylophone => "iron_xylophone",
            Self::Piglin => "piglin",
            Self::Pling => "pling",
            Self::Skeleton => "skeleton",
            Self::Snare => "snare",
            Self::Trumpet => "trumpet",
            Self::TrumpetExposed => "trumpet_exposed",
            Self::TrumpetOxidized => "trumpet_oxidized",
            Self::TrumpetWeathered => "trumpet_weathered",
            Self::WitherSkeleton => "wither_skeleton",
            Self::Xylophone => "xylophone",
            Self::Zombie => "zombie",
        }
    }
    pub const fn to_value(self) -> Value {
        match self {
            Self::Banjo => Value::Banjo,
            Self::Basedrum => Value::Basedrum,
            Self::Bass => Value::Bass,
            Self::Bell => Value::Bell,
            Self::Bit => Value::Bit,
            Self::Chime => Value::Chime,
            Self::CowBell => Value::CowBell,
            Self::Creeper => Value::Creeper,
            Self::CustomHead => Value::CustomHead,
            Self::Didgeridoo => Value::Didgeridoo,
            Self::Dragon => Value::Dragon,
            Self::Flute => Value::Flute,
            Self::Guitar => Value::Guitar,
            Self::Harp => Value::Harp,
            Self::Hat => Value::Hat,
            Self::IronXylophone => Value::IronXylophone,
            Self::Piglin => Value::Piglin,
            Self::Pling => Value::Pling,
            Self::Skeleton => Value::Skeleton,
            Self::Snare => Value::Snare,
            Self::Trumpet => Value::Trumpet,
            Self::TrumpetExposed => Value::TrumpetExposed,
            Self::TrumpetOxidized => Value::TrumpetOxidized,
            Self::TrumpetWeathered => Value::TrumpetWeathered,
            Self::WitherSkeleton => Value::WitherSkeleton,
            Self::Xylophone => Value::Xylophone,
            Self::Zombie => Value::Zombie,
        }
    }
    pub const fn from_value(v: Value) -> Option<Self> {
        match v {
            Value::Banjo => Some(Self::Banjo),
            Value::Basedrum => Some(Self::Basedrum),
            Value::Bass => Some(Self::Bass),
            Value::Bell => Some(Self::Bell),
            Value::Bit => Some(Self::Bit),
            Value::Chime => Some(Self::Chime),
            Value::CowBell => Some(Self::CowBell),
            Value::Creeper => Some(Self::Creeper),
            Value::CustomHead => Some(Self::CustomHead),
            Value::Didgeridoo => Some(Self::Didgeridoo),
            Value::Dragon => Some(Self::Dragon),
            Value::Flute => Some(Self::Flute),
            Value::Guitar => Some(Self::Guitar),
            Value::Harp => Some(Self::Harp),
            Value::Hat => Some(Self::Hat),
            Value::IronXylophone => Some(Self::IronXylophone),
            Value::Piglin => Some(Self::Piglin),
            Value::Pling => Some(Self::Pling),
            Value::Skeleton => Some(Self::Skeleton),
            Value::Snare => Some(Self::Snare),
            Value::Trumpet => Some(Self::Trumpet),
            Value::TrumpetExposed => Some(Self::TrumpetExposed),
            Value::TrumpetOxidized => Some(Self::TrumpetOxidized),
            Value::TrumpetWeathered => Some(Self::TrumpetWeathered),
            Value::WitherSkeleton => Some(Self::WitherSkeleton),
            Value::Xylophone => Some(Self::Xylophone),
            Value::Zombie => Some(Self::Zombie),
            _ => None,
        }
    }
}

impl Facing {
    pub const fn opposite(self) -> Self {
        match self {
            Facing::North => Facing::South,
            Facing::South => Facing::North,
            Facing::East => Facing::West,
            Facing::West => Facing::East,
            Facing::Up => Facing::Down,
            Facing::Down => Facing::Up,
        }
    }
    pub const fn clockwise(self) -> Self {
        match self {
            Facing::North => Facing::East,
            Facing::East => Facing::South,
            Facing::South => Facing::West,
            Facing::West => Facing::North,
            Facing::Up => Facing::Up,
            Facing::Down => Facing::Down,
        }
    }
    pub const fn counter_clockwise(self) -> Self {
        self.clockwise().clockwise().clockwise()
    }
    /// 26.4.1 `Direction` step vector (matching `qexed_play_world::redstone::facing_offset`).
    #[inline]
    pub const fn offset(self) -> (i32, i32, i32) {
        match self {
            Facing::Down => (0, -1, 0),
            Facing::Up => (0, 1, 0),
            Facing::North => (0, 0, -1),
            Facing::South => (0, 0, 1),
            Facing::West => (-1, 0, 0),
            Facing::East => (1, 0, 0),
        }
    }
}
