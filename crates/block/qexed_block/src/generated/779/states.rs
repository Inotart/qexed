// GENERATED FILE — DO NOT EDIT.
// Regenerate with: python crates/block/qexed_block/tools/gen_blocks.py --apply
// Sources: registry_779.gz + joined-26.4.1.jar (protocol 779).

#![allow(clippy::large_const_arrays)]

use super::props::*;
use super::registry::*;

/// Compact mixed-radix schema for one block's state space.
pub struct BlockSchema {
    pub base: u32,
    pub count: u16,
    pub props_offset: u16,
    pub props_len: u8,
}
pub struct PropSchema {
    pub prop: u8,
    pub stride: u16,
    pub values_offset: u16,
    pub values_len: u8,
}
pub const BLOCK_SCHEMAS: [BlockSchema; 1311] = [
    BlockSchema { base: 0, count: 1, props_offset: 0, props_len: 0 }, BlockSchema { base: 1, count: 1, props_offset: 0, props_len: 0 }, BlockSchema { base: 2, count: 1, props_offset: 0, props_len: 0 }, BlockSchema { base: 3, count: 1, props_offset: 0, props_len: 0 },
    BlockSchema { base: 4, count: 1, props_offset: 0, props_len: 0 }, BlockSchema { base: 5, count: 1, props_offset: 0, props_len: 0 }, BlockSchema { base: 6, count: 1, props_offset: 0, props_len: 0 }, BlockSchema { base: 7, count: 1, props_offset: 0, props_len: 0 },
    BlockSchema { base: 8, count: 2, props_offset: 0, props_len: 1 }, BlockSchema { base: 10, count: 1, props_offset: 1, props_len: 0 }, BlockSchema { base: 11, count: 1, props_offset: 1, props_len: 0 }, BlockSchema { base: 12, count: 2, props_offset: 1, props_len: 1 },
    BlockSchema { base: 14, count: 1, props_offset: 2, props_len: 0 }, BlockSchema { base: 15, count: 1, props_offset: 2, props_len: 0 }, BlockSchema { base: 16, count: 1, props_offset: 2, props_len: 0 }, BlockSchema { base: 17, count: 1, props_offset: 2, props_len: 0 },
    BlockSchema { base: 18, count: 1, props_offset: 2, props_len: 0 }, BlockSchema { base: 19, count: 1, props_offset: 2, props_len: 0 }, BlockSchema { base: 20, count: 1, props_offset: 2, props_len: 0 }, BlockSchema { base: 21, count: 1, props_offset: 2, props_len: 0 },
    BlockSchema { base: 22, count: 3, props_offset: 2, props_len: 1 }, BlockSchema { base: 25, count: 1, props_offset: 3, props_len: 0 }, BlockSchema { base: 26, count: 1, props_offset: 3, props_len: 0 }, BlockSchema { base: 27, count: 1, props_offset: 3, props_len: 0 },
    BlockSchema { base: 28, count: 1, props_offset: 3, props_len: 0 }, BlockSchema { base: 29, count: 1, props_offset: 3, props_len: 0 }, BlockSchema { base: 30, count: 2, props_offset: 3, props_len: 1 }, BlockSchema { base: 32, count: 2, props_offset: 4, props_len: 1 },
    BlockSchema { base: 34, count: 2, props_offset: 5, props_len: 1 }, BlockSchema { base: 36, count: 2, props_offset: 6, props_len: 1 }, BlockSchema { base: 38, count: 2, props_offset: 7, props_len: 1 }, BlockSchema { base: 40, count: 2, props_offset: 8, props_len: 1 },
    BlockSchema { base: 42, count: 2, props_offset: 9, props_len: 1 }, BlockSchema { base: 44, count: 2, props_offset: 10, props_len: 1 }, BlockSchema { base: 46, count: 40, props_offset: 11, props_len: 4 }, BlockSchema { base: 86, count: 2, props_offset: 15, props_len: 1 },
    BlockSchema { base: 88, count: 1, props_offset: 16, props_len: 0 }, BlockSchema { base: 89, count: 16, props_offset: 16, props_len: 1 }, BlockSchema { base: 105, count: 16, props_offset: 17, props_len: 1 }, BlockSchema { base: 121, count: 1, props_offset: 18, props_len: 0 },
    BlockSchema { base: 122, count: 4, props_offset: 18, props_len: 1 }, BlockSchema { base: 126, count: 1, props_offset: 19, props_len: 0 }, BlockSchema { base: 127, count: 1, props_offset: 19, props_len: 0 }, BlockSchema { base: 128, count: 4, props_offset: 19, props_len: 1 },
    BlockSchema { base: 132, count: 1, props_offset: 20, props_len: 0 }, BlockSchema { base: 133, count: 1, props_offset: 20, props_len: 0 }, BlockSchema { base: 134, count: 1, props_offset: 20, props_len: 0 }, BlockSchema { base: 135, count: 1, props_offset: 20, props_len: 0 },
    BlockSchema { base: 136, count: 1, props_offset: 20, props_len: 0 }, BlockSchema { base: 137, count: 1, props_offset: 20, props_len: 0 }, BlockSchema { base: 138, count: 1, props_offset: 20, props_len: 0 }, BlockSchema { base: 139, count: 3, props_offset: 20, props_len: 1 },
    BlockSchema { base: 142, count: 3, props_offset: 21, props_len: 1 }, BlockSchema { base: 145, count: 3, props_offset: 22, props_len: 1 }, BlockSchema { base: 148, count: 3, props_offset: 23, props_len: 1 }, BlockSchema { base: 151, count: 3, props_offset: 24, props_len: 1 },
    BlockSchema { base: 154, count: 3, props_offset: 25, props_len: 1 }, BlockSchema { base: 157, count: 3, props_offset: 26, props_len: 1 }, BlockSchema { base: 160, count: 3, props_offset: 27, props_len: 1 }, BlockSchema { base: 163, count: 3, props_offset: 28, props_len: 1 },
    BlockSchema { base: 166, count: 3, props_offset: 29, props_len: 1 }, BlockSchema { base: 169, count: 2, props_offset: 30, props_len: 1 }, BlockSchema { base: 171, count: 3, props_offset: 31, props_len: 1 }, BlockSchema { base: 174, count: 3, props_offset: 32, props_len: 1 },
    BlockSchema { base: 177, count: 3, props_offset: 33, props_len: 1 }, BlockSchema { base: 180, count: 3, props_offset: 34, props_len: 1 }, BlockSchema { base: 183, count: 3, props_offset: 35, props_len: 1 }, BlockSchema { base: 186, count: 3, props_offset: 36, props_len: 1 },
    BlockSchema { base: 189, count: 3, props_offset: 37, props_len: 1 }, BlockSchema { base: 192, count: 3, props_offset: 38, props_len: 1 }, BlockSchema { base: 195, count: 3, props_offset: 39, props_len: 1 }, BlockSchema { base: 198, count: 3, props_offset: 40, props_len: 1 },
    BlockSchema { base: 201, count: 3, props_offset: 41, props_len: 1 }, BlockSchema { base: 204, count: 3, props_offset: 42, props_len: 1 }, BlockSchema { base: 207, count: 3, props_offset: 43, props_len: 1 }, BlockSchema { base: 210, count: 3, props_offset: 44, props_len: 1 },
    BlockSchema { base: 213, count: 3, props_offset: 45, props_len: 1 }, BlockSchema { base: 216, count: 3, props_offset: 46, props_len: 1 }, BlockSchema { base: 219, count: 3, props_offset: 47, props_len: 1 }, BlockSchema { base: 222, count: 3, props_offset: 48, props_len: 1 },
    BlockSchema { base: 225, count: 3, props_offset: 49, props_len: 1 }, BlockSchema { base: 228, count: 3, props_offset: 50, props_len: 1 }, BlockSchema { base: 231, count: 3, props_offset: 51, props_len: 1 }, BlockSchema { base: 234, count: 3, props_offset: 52, props_len: 1 },
    BlockSchema { base: 237, count: 3, props_offset: 53, props_len: 1 }, BlockSchema { base: 240, count: 3, props_offset: 54, props_len: 1 }, BlockSchema { base: 243, count: 3, props_offset: 55, props_len: 1 }, BlockSchema { base: 246, count: 3, props_offset: 56, props_len: 1 },
    BlockSchema { base: 249, count: 3, props_offset: 57, props_len: 1 }, BlockSchema { base: 252, count: 3, props_offset: 58, props_len: 1 }, BlockSchema { base: 255, count: 3, props_offset: 59, props_len: 1 }, BlockSchema { base: 258, count: 3, props_offset: 60, props_len: 1 },
    BlockSchema { base: 261, count: 3, props_offset: 61, props_len: 1 }, BlockSchema { base: 264, count: 3, props_offset: 62, props_len: 1 }, BlockSchema { base: 267, count: 28, props_offset: 63, props_len: 3 }, BlockSchema { base: 295, count: 28, props_offset: 66, props_len: 3 },
    BlockSchema { base: 323, count: 28, props_offset: 69, props_len: 3 }, BlockSchema { base: 351, count: 28, props_offset: 72, props_len: 3 }, BlockSchema { base: 379, count: 28, props_offset: 75, props_len: 3 }, BlockSchema { base: 407, count: 28, props_offset: 78, props_len: 3 },
    BlockSchema { base: 435, count: 28, props_offset: 81, props_len: 3 }, BlockSchema { base: 463, count: 28, props_offset: 84, props_len: 3 }, BlockSchema { base: 491, count: 28, props_offset: 87, props_len: 3 }, BlockSchema { base: 519, count: 28, props_offset: 90, props_len: 3 },
    BlockSchema { base: 547, count: 28, props_offset: 93, props_len: 3 }, BlockSchema { base: 575, count: 28, props_offset: 96, props_len: 3 }, BlockSchema { base: 603, count: 28, props_offset: 99, props_len: 3 }, BlockSchema { base: 631, count: 28, props_offset: 102, props_len: 3 },
    BlockSchema { base: 659, count: 1, props_offset: 105, props_len: 0 }, BlockSchema { base: 660, count: 1, props_offset: 105, props_len: 0 }, BlockSchema { base: 661, count: 1, props_offset: 105, props_len: 0 }, BlockSchema { base: 662, count: 1, props_offset: 105, props_len: 0 },
    BlockSchema { base: 663, count: 1, props_offset: 105, props_len: 0 }, BlockSchema { base: 664, count: 1, props_offset: 105, props_len: 0 }, BlockSchema { base: 665, count: 12, props_offset: 105, props_len: 2 }, BlockSchema { base: 677, count: 1, props_offset: 107, props_len: 0 },
    BlockSchema { base: 678, count: 1, props_offset: 107, props_len: 0 }, BlockSchema { base: 679, count: 1, props_offset: 107, props_len: 0 }, BlockSchema { base: 680, count: 1350, props_offset: 107, props_len: 3 }, BlockSchema { base: 2030, count: 16, props_offset: 110, props_len: 3 },
    BlockSchema { base: 2046, count: 16, props_offset: 113, props_len: 3 }, BlockSchema { base: 2062, count: 16, props_offset: 116, props_len: 3 }, BlockSchema { base: 2078, count: 16, props_offset: 119, props_len: 3 }, BlockSchema { base: 2094, count: 16, props_offset: 122, props_len: 3 },
    BlockSchema { base: 2110, count: 16, props_offset: 125, props_len: 3 }, BlockSchema { base: 2126, count: 16, props_offset: 128, props_len: 3 }, BlockSchema { base: 2142, count: 16, props_offset: 131, props_len: 3 }, BlockSchema { base: 2158, count: 16, props_offset: 134, props_len: 3 },
    BlockSchema { base: 2174, count: 16, props_offset: 137, props_len: 3 }, BlockSchema { base: 2190, count: 16, props_offset: 140, props_len: 3 }, BlockSchema { base: 2206, count: 16, props_offset: 143, props_len: 3 }, BlockSchema { base: 2222, count: 16, props_offset: 146, props_len: 3 },
    BlockSchema { base: 2238, count: 16, props_offset: 149, props_len: 3 }, BlockSchema { base: 2254, count: 16, props_offset: 152, props_len: 3 }, BlockSchema { base: 2270, count: 16, props_offset: 155, props_len: 3 }, BlockSchema { base: 2286, count: 16, props_offset: 158, props_len: 3 },
    BlockSchema { base: 2302, count: 24, props_offset: 161, props_len: 3 }, BlockSchema { base: 2326, count: 24, props_offset: 164, props_len: 3 }, BlockSchema { base: 2350, count: 12, props_offset: 167, props_len: 2 }, BlockSchema { base: 2362, count: 1, props_offset: 169, props_len: 0 },
    BlockSchema { base: 2363, count: 1, props_offset: 169, props_len: 0 }, BlockSchema { base: 2364, count: 1, props_offset: 169, props_len: 0 }, BlockSchema { base: 2365, count: 1, props_offset: 169, props_len: 0 }, BlockSchema { base: 2366, count: 1, props_offset: 169, props_len: 0 },
    BlockSchema { base: 2367, count: 1, props_offset: 169, props_len: 0 }, BlockSchema { base: 2368, count: 1, props_offset: 169, props_len: 0 }, BlockSchema { base: 2369, count: 1, props_offset: 169, props_len: 0 }, BlockSchema { base: 2370, count: 1, props_offset: 169, props_len: 0 },
    BlockSchema { base: 2371, count: 2, props_offset: 169, props_len: 1 }, BlockSchema { base: 2373, count: 12, props_offset: 170, props_len: 2 }, BlockSchema { base: 2385, count: 24, props_offset: 172, props_len: 3 }, BlockSchema { base: 2409, count: 1, props_offset: 175, props_len: 0 },
    BlockSchema { base: 2410, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2411, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2412, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2413, count: 1, props_offset: 175, props_len: 0 },
    BlockSchema { base: 2414, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2415, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2416, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2417, count: 1, props_offset: 175, props_len: 0 },
    BlockSchema { base: 2418, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2419, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2420, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2421, count: 1, props_offset: 175, props_len: 0 },
    BlockSchema { base: 2422, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2423, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2424, count: 1, props_offset: 175, props_len: 0 }, BlockSchema { base: 2425, count: 80, props_offset: 175, props_len: 4 },
    BlockSchema { base: 2505, count: 80, props_offset: 179, props_len: 4 }, BlockSchema { base: 2585, count: 80, props_offset: 183, props_len: 4 }, BlockSchema { base: 2665, count: 80, props_offset: 187, props_len: 4 }, BlockSchema { base: 2745, count: 80, props_offset: 191, props_len: 4 },
    BlockSchema { base: 2825, count: 80, props_offset: 195, props_len: 4 }, BlockSchema { base: 2905, count: 80, props_offset: 199, props_len: 4 }, BlockSchema { base: 2985, count: 80, props_offset: 203, props_len: 4 }, BlockSchema { base: 3065, count: 80, props_offset: 207, props_len: 4 },
    BlockSchema { base: 3145, count: 80, props_offset: 211, props_len: 4 }, BlockSchema { base: 3225, count: 80, props_offset: 215, props_len: 4 }, BlockSchema { base: 3305, count: 80, props_offset: 219, props_len: 4 }, BlockSchema { base: 3385, count: 80, props_offset: 223, props_len: 4 },
    BlockSchema { base: 3465, count: 80, props_offset: 227, props_len: 4 }, BlockSchema { base: 3545, count: 80, props_offset: 231, props_len: 4 }, BlockSchema { base: 3625, count: 80, props_offset: 235, props_len: 4 }, BlockSchema { base: 3705, count: 6, props_offset: 239, props_len: 2 },
    BlockSchema { base: 3711, count: 6, props_offset: 241, props_len: 2 }, BlockSchema { base: 3717, count: 6, props_offset: 243, props_len: 2 }, BlockSchema { base: 3723, count: 6, props_offset: 245, props_len: 2 }, BlockSchema { base: 3729, count: 6, props_offset: 247, props_len: 2 },
    BlockSchema { base: 3735, count: 6, props_offset: 249, props_len: 2 }, BlockSchema { base: 3741, count: 6, props_offset: 251, props_len: 2 }, BlockSchema { base: 3747, count: 6, props_offset: 253, props_len: 2 }, BlockSchema { base: 3753, count: 6, props_offset: 255, props_len: 2 },
    BlockSchema { base: 3759, count: 6, props_offset: 257, props_len: 2 }, BlockSchema { base: 3765, count: 6, props_offset: 259, props_len: 2 }, BlockSchema { base: 3771, count: 6, props_offset: 261, props_len: 2 }, BlockSchema { base: 3777, count: 6, props_offset: 263, props_len: 2 },
    BlockSchema { base: 3783, count: 6, props_offset: 265, props_len: 2 }, BlockSchema { base: 3789, count: 6, props_offset: 267, props_len: 2 }, BlockSchema { base: 3795, count: 6, props_offset: 269, props_len: 2 }, BlockSchema { base: 3801, count: 12, props_offset: 271, props_len: 2 },
    BlockSchema { base: 3813, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3814, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3815, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3816, count: 1, props_offset: 273, props_len: 0 },
    BlockSchema { base: 3817, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3818, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3819, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3820, count: 1, props_offset: 273, props_len: 0 },
    BlockSchema { base: 3821, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3822, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3823, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3824, count: 1, props_offset: 273, props_len: 0 },
    BlockSchema { base: 3825, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3826, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3827, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3828, count: 1, props_offset: 273, props_len: 0 },
    BlockSchema { base: 3829, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3830, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3831, count: 1, props_offset: 273, props_len: 0 }, BlockSchema { base: 3832, count: 1, props_offset: 273, props_len: 0 },
    BlockSchema { base: 3833, count: 2, props_offset: 273, props_len: 1 }, BlockSchema { base: 3835, count: 1, props_offset: 274, props_len: 0 }, BlockSchema { base: 3836, count: 256, props_offset: 274, props_len: 7 }, BlockSchema { base: 4092, count: 64, props_offset: 281, props_len: 4 },
    BlockSchema { base: 4156, count: 64, props_offset: 285, props_len: 4 }, BlockSchema { base: 4220, count: 64, props_offset: 289, props_len: 4 }, BlockSchema { base: 4284, count: 64, props_offset: 293, props_len: 4 }, BlockSchema { base: 4348, count: 64, props_offset: 297, props_len: 4 },
    BlockSchema { base: 4412, count: 64, props_offset: 301, props_len: 4 }, BlockSchema { base: 4476, count: 64, props_offset: 305, props_len: 4 }, BlockSchema { base: 4540, count: 64, props_offset: 309, props_len: 4 }, BlockSchema { base: 4604, count: 64, props_offset: 313, props_len: 4 },
    BlockSchema { base: 4668, count: 64, props_offset: 317, props_len: 4 }, BlockSchema { base: 4732, count: 64, props_offset: 321, props_len: 4 }, BlockSchema { base: 4796, count: 64, props_offset: 325, props_len: 4 }, BlockSchema { base: 4860, count: 64, props_offset: 329, props_len: 4 },
    BlockSchema { base: 4924, count: 1, props_offset: 333, props_len: 0 }, BlockSchema { base: 4925, count: 1, props_offset: 333, props_len: 0 }, BlockSchema { base: 4926, count: 1, props_offset: 333, props_len: 0 }, BlockSchema { base: 4927, count: 4, props_offset: 333, props_len: 1 },
    BlockSchema { base: 4931, count: 512, props_offset: 334, props_len: 6 }, BlockSchema { base: 5443, count: 1, props_offset: 340, props_len: 0 }, BlockSchema { base: 5444, count: 1, props_offset: 340, props_len: 0 }, BlockSchema { base: 5445, count: 18, props_offset: 340, props_len: 3 },
    BlockSchema { base: 5463, count: 80, props_offset: 343, props_len: 4 }, BlockSchema { base: 5543, count: 24, props_offset: 347, props_len: 3 }, BlockSchema { base: 5567, count: 1296, props_offset: 350, props_len: 5 }, BlockSchema { base: 6863, count: 1, props_offset: 355, props_len: 0 },
    BlockSchema { base: 6864, count: 1, props_offset: 355, props_len: 0 }, BlockSchema { base: 6865, count: 1, props_offset: 355, props_len: 0 }, BlockSchema { base: 6866, count: 1, props_offset: 355, props_len: 0 }, BlockSchema { base: 6867, count: 8, props_offset: 355, props_len: 1 },
    BlockSchema { base: 6875, count: 8, props_offset: 356, props_len: 1 }, BlockSchema { base: 6883, count: 8, props_offset: 357, props_len: 2 }, BlockSchema { base: 6891, count: 32, props_offset: 359, props_len: 2 }, BlockSchema { base: 6923, count: 32, props_offset: 361, props_len: 2 },
    BlockSchema { base: 6955, count: 32, props_offset: 363, props_len: 2 }, BlockSchema { base: 6987, count: 32, props_offset: 365, props_len: 2 }, BlockSchema { base: 7019, count: 32, props_offset: 367, props_len: 2 }, BlockSchema { base: 7051, count: 32, props_offset: 369, props_len: 2 },
    BlockSchema { base: 7083, count: 32, props_offset: 371, props_len: 2 }, BlockSchema { base: 7115, count: 32, props_offset: 373, props_len: 2 }, BlockSchema { base: 7147, count: 32, props_offset: 375, props_len: 2 }, BlockSchema { base: 7179, count: 32, props_offset: 377, props_len: 2 },
    BlockSchema { base: 7211, count: 32, props_offset: 379, props_len: 2 }, BlockSchema { base: 7243, count: 64, props_offset: 381, props_len: 5 }, BlockSchema { base: 7307, count: 8, props_offset: 386, props_len: 2 }, BlockSchema { base: 7315, count: 20, props_offset: 388, props_len: 2 },
    BlockSchema { base: 7335, count: 80, props_offset: 390, props_len: 4 }, BlockSchema { base: 7415, count: 8, props_offset: 394, props_len: 2 }, BlockSchema { base: 7423, count: 8, props_offset: 396, props_len: 2 }, BlockSchema { base: 7431, count: 8, props_offset: 398, props_len: 2 },
    BlockSchema { base: 7439, count: 8, props_offset: 400, props_len: 2 }, BlockSchema { base: 7447, count: 8, props_offset: 402, props_len: 2 }, BlockSchema { base: 7455, count: 8, props_offset: 404, props_len: 2 }, BlockSchema { base: 7463, count: 8, props_offset: 406, props_len: 2 },
    BlockSchema { base: 7471, count: 8, props_offset: 408, props_len: 2 }, BlockSchema { base: 7479, count: 8, props_offset: 410, props_len: 2 }, BlockSchema { base: 7487, count: 8, props_offset: 412, props_len: 2 }, BlockSchema { base: 7495, count: 8, props_offset: 414, props_len: 2 },
    BlockSchema { base: 7503, count: 64, props_offset: 416, props_len: 3 }, BlockSchema { base: 7567, count: 64, props_offset: 419, props_len: 3 }, BlockSchema { base: 7631, count: 64, props_offset: 422, props_len: 3 }, BlockSchema { base: 7695, count: 64, props_offset: 425, props_len: 3 },
    BlockSchema { base: 7759, count: 64, props_offset: 428, props_len: 3 }, BlockSchema { base: 7823, count: 64, props_offset: 431, props_len: 3 }, BlockSchema { base: 7887, count: 64, props_offset: 434, props_len: 3 }, BlockSchema { base: 7951, count: 64, props_offset: 437, props_len: 3 },
    BlockSchema { base: 8015, count: 64, props_offset: 440, props_len: 3 }, BlockSchema { base: 8079, count: 64, props_offset: 443, props_len: 3 }, BlockSchema { base: 8143, count: 64, props_offset: 446, props_len: 3 }, BlockSchema { base: 8207, count: 64, props_offset: 449, props_len: 3 },
    BlockSchema { base: 8271, count: 64, props_offset: 452, props_len: 3 }, BlockSchema { base: 8335, count: 8, props_offset: 455, props_len: 2 }, BlockSchema { base: 8343, count: 8, props_offset: 457, props_len: 2 }, BlockSchema { base: 8351, count: 8, props_offset: 459, props_len: 2 },
    BlockSchema { base: 8359, count: 8, props_offset: 461, props_len: 2 }, BlockSchema { base: 8367, count: 8, props_offset: 463, props_len: 2 }, BlockSchema { base: 8375, count: 8, props_offset: 465, props_len: 2 }, BlockSchema { base: 8383, count: 8, props_offset: 467, props_len: 2 },
    BlockSchema { base: 8391, count: 8, props_offset: 469, props_len: 2 }, BlockSchema { base: 8399, count: 8, props_offset: 471, props_len: 2 }, BlockSchema { base: 8407, count: 8, props_offset: 473, props_len: 2 }, BlockSchema { base: 8415, count: 8, props_offset: 475, props_len: 2 },
    BlockSchema { base: 8423, count: 8, props_offset: 477, props_len: 2 }, BlockSchema { base: 8431, count: 8, props_offset: 479, props_len: 2 }, BlockSchema { base: 8439, count: 24, props_offset: 481, props_len: 3 }, BlockSchema { base: 8463, count: 2, props_offset: 484, props_len: 1 },
    BlockSchema { base: 8465, count: 64, props_offset: 485, props_len: 5 }, BlockSchema { base: 8529, count: 2, props_offset: 490, props_len: 1 }, BlockSchema { base: 8531, count: 2, props_offset: 491, props_len: 1 }, BlockSchema { base: 8533, count: 2, props_offset: 492, props_len: 1 },
    BlockSchema { base: 8535, count: 2, props_offset: 493, props_len: 1 }, BlockSchema { base: 8537, count: 2, props_offset: 494, props_len: 1 }, BlockSchema { base: 8539, count: 2, props_offset: 495, props_len: 1 }, BlockSchema { base: 8541, count: 2, props_offset: 496, props_len: 1 },
    BlockSchema { base: 8543, count: 2, props_offset: 497, props_len: 1 }, BlockSchema { base: 8545, count: 2, props_offset: 498, props_len: 1 }, BlockSchema { base: 8547, count: 2, props_offset: 499, props_len: 1 }, BlockSchema { base: 8549, count: 2, props_offset: 500, props_len: 1 },
    BlockSchema { base: 8551, count: 2, props_offset: 501, props_len: 1 }, BlockSchema { base: 8553, count: 2, props_offset: 502, props_len: 1 }, BlockSchema { base: 8555, count: 2, props_offset: 503, props_len: 1 }, BlockSchema { base: 8557, count: 8, props_offset: 504, props_len: 2 },
    BlockSchema { base: 8565, count: 24, props_offset: 506, props_len: 3 }, BlockSchema { base: 8589, count: 8, props_offset: 509, props_len: 1 }, BlockSchema { base: 8597, count: 1, props_offset: 510, props_len: 0 }, BlockSchema { base: 8598, count: 1, props_offset: 510, props_len: 0 },
    BlockSchema { base: 8599, count: 1, props_offset: 510, props_len: 0 }, BlockSchema { base: 8600, count: 6, props_offset: 510, props_len: 2 }, BlockSchema { base: 8606, count: 80, props_offset: 512, props_len: 4 }, BlockSchema { base: 8686, count: 324, props_offset: 516, props_len: 6 },
    BlockSchema { base: 9010, count: 16, props_offset: 522, props_len: 1 }, BlockSchema { base: 9026, count: 1, props_offset: 523, props_len: 0 }, BlockSchema { base: 9027, count: 1, props_offset: 523, props_len: 0 }, BlockSchema { base: 9028, count: 16, props_offset: 523, props_len: 1 },
    BlockSchema { base: 9044, count: 4, props_offset: 524, props_len: 2 }, BlockSchema { base: 9048, count: 32, props_offset: 526, props_len: 5 }, BlockSchema { base: 9080, count: 1, props_offset: 531, props_len: 0 }, BlockSchema { base: 9081, count: 1, props_offset: 531, props_len: 0 },
    BlockSchema { base: 9082, count: 1, props_offset: 531, props_len: 0 }, BlockSchema { base: 9083, count: 3, props_offset: 531, props_len: 1 }, BlockSchema { base: 9086, count: 3, props_offset: 532, props_len: 1 }, BlockSchema { base: 9089, count: 1, props_offset: 533, props_len: 0 },
    BlockSchema { base: 9090, count: 4, props_offset: 533, props_len: 1 }, BlockSchema { base: 9094, count: 1, props_offset: 534, props_len: 0 }, BlockSchema { base: 9095, count: 4, props_offset: 534, props_len: 1 }, BlockSchema { base: 9099, count: 1, props_offset: 535, props_len: 0 },
    BlockSchema { base: 9100, count: 2, props_offset: 535, props_len: 1 }, BlockSchema { base: 9102, count: 4, props_offset: 536, props_len: 1 }, BlockSchema { base: 9106, count: 4, props_offset: 537, props_len: 1 }, BlockSchema { base: 9110, count: 7, props_offset: 538, props_len: 1 },
    BlockSchema { base: 9117, count: 64, props_offset: 539, props_len: 4 }, BlockSchema { base: 9181, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9182, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9183, count: 1, props_offset: 543, props_len: 0 },
    BlockSchema { base: 9184, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9185, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9186, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9187, count: 1, props_offset: 543, props_len: 0 },
    BlockSchema { base: 9188, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9189, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9190, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9191, count: 1, props_offset: 543, props_len: 0 },
    BlockSchema { base: 9192, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9193, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9194, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9195, count: 1, props_offset: 543, props_len: 0 },
    BlockSchema { base: 9196, count: 1, props_offset: 543, props_len: 0 }, BlockSchema { base: 9197, count: 64, props_offset: 543, props_len: 5 }, BlockSchema { base: 9261, count: 64, props_offset: 548, props_len: 5 }, BlockSchema { base: 9325, count: 64, props_offset: 553, props_len: 5 },
    BlockSchema { base: 9389, count: 64, props_offset: 558, props_len: 5 }, BlockSchema { base: 9453, count: 64, props_offset: 563, props_len: 5 }, BlockSchema { base: 9517, count: 64, props_offset: 568, props_len: 5 }, BlockSchema { base: 9581, count: 64, props_offset: 573, props_len: 5 },
    BlockSchema { base: 9645, count: 64, props_offset: 578, props_len: 5 }, BlockSchema { base: 9709, count: 64, props_offset: 583, props_len: 5 }, BlockSchema { base: 9773, count: 64, props_offset: 588, props_len: 5 }, BlockSchema { base: 9837, count: 64, props_offset: 593, props_len: 5 },
    BlockSchema { base: 9901, count: 1, props_offset: 598, props_len: 0 }, BlockSchema { base: 9902, count: 1, props_offset: 598, props_len: 0 }, BlockSchema { base: 9903, count: 1, props_offset: 598, props_len: 0 }, BlockSchema { base: 9904, count: 1, props_offset: 598, props_len: 0 },
    BlockSchema { base: 9905, count: 1, props_offset: 598, props_len: 0 }, BlockSchema { base: 9906, count: 1, props_offset: 598, props_len: 0 }, BlockSchema { base: 9907, count: 1, props_offset: 598, props_len: 0 }, BlockSchema { base: 9908, count: 1, props_offset: 598, props_len: 0 },
    BlockSchema { base: 9909, count: 1, props_offset: 598, props_len: 0 }, BlockSchema { base: 9910, count: 1, props_offset: 598, props_len: 0 }, BlockSchema { base: 9911, count: 1, props_offset: 598, props_len: 0 }, BlockSchema { base: 9912, count: 1, props_offset: 598, props_len: 0 },
    BlockSchema { base: 9913, count: 64, props_offset: 598, props_len: 6 }, BlockSchema { base: 9977, count: 64, props_offset: 604, props_len: 6 }, BlockSchema { base: 10041, count: 64, props_offset: 610, props_len: 6 }, BlockSchema { base: 10105, count: 32, props_offset: 616, props_len: 5 },
    BlockSchema { base: 10137, count: 32, props_offset: 621, props_len: 5 }, BlockSchema { base: 10169, count: 32, props_offset: 626, props_len: 5 }, BlockSchema { base: 10201, count: 32, props_offset: 631, props_len: 5 }, BlockSchema { base: 10233, count: 32, props_offset: 636, props_len: 5 },
    BlockSchema { base: 10265, count: 32, props_offset: 641, props_len: 5 }, BlockSchema { base: 10297, count: 32, props_offset: 646, props_len: 5 }, BlockSchema { base: 10329, count: 32, props_offset: 651, props_len: 5 }, BlockSchema { base: 10361, count: 32, props_offset: 656, props_len: 5 },
    BlockSchema { base: 10393, count: 6, props_offset: 661, props_len: 2 }, BlockSchema { base: 10399, count: 6, props_offset: 663, props_len: 2 }, BlockSchema { base: 10405, count: 6, props_offset: 665, props_len: 2 }, BlockSchema { base: 10411, count: 6, props_offset: 667, props_len: 2 },
    BlockSchema { base: 10417, count: 6, props_offset: 669, props_len: 2 }, BlockSchema { base: 10423, count: 6, props_offset: 671, props_len: 2 }, BlockSchema { base: 10429, count: 6, props_offset: 673, props_len: 2 }, BlockSchema { base: 10435, count: 6, props_offset: 675, props_len: 2 },
    BlockSchema { base: 10441, count: 6, props_offset: 677, props_len: 2 }, BlockSchema { base: 10447, count: 32, props_offset: 679, props_len: 5 }, BlockSchema { base: 10479, count: 1, props_offset: 684, props_len: 0 }, BlockSchema { base: 10480, count: 1, props_offset: 684, props_len: 0 },
    BlockSchema { base: 10481, count: 4, props_offset: 684, props_len: 1 }, BlockSchema { base: 10485, count: 4, props_offset: 685, props_len: 1 }, BlockSchema { base: 10489, count: 8, props_offset: 686, props_len: 1 }, BlockSchema { base: 10497, count: 8, props_offset: 687, props_len: 1 },
    BlockSchema { base: 10505, count: 32, props_offset: 688, props_len: 5 }, BlockSchema { base: 10537, count: 128, props_offset: 693, props_len: 7 }, BlockSchema { base: 10665, count: 128, props_offset: 700, props_len: 7 }, BlockSchema { base: 10793, count: 32, props_offset: 707, props_len: 4 },
    BlockSchema { base: 10825, count: 80, props_offset: 711, props_len: 4 }, BlockSchema { base: 10905, count: 80, props_offset: 715, props_len: 4 }, BlockSchema { base: 10985, count: 80, props_offset: 719, props_len: 4 }, BlockSchema { base: 11065, count: 2, props_offset: 723, props_len: 1 },
    BlockSchema { base: 11067, count: 1, props_offset: 724, props_len: 0 }, BlockSchema { base: 11068, count: 1, props_offset: 724, props_len: 0 }, BlockSchema { base: 11069, count: 1, props_offset: 724, props_len: 0 }, BlockSchema { base: 11070, count: 80, props_offset: 724, props_len: 4 },
    BlockSchema { base: 11150, count: 6, props_offset: 728, props_len: 2 }, BlockSchema { base: 11156, count: 324, props_offset: 730, props_len: 6 }, BlockSchema { base: 11480, count: 1, props_offset: 736, props_len: 0 }, BlockSchema { base: 11481, count: 1, props_offset: 736, props_len: 0 },
    BlockSchema { base: 11482, count: 32, props_offset: 736, props_len: 5 }, BlockSchema { base: 11514, count: 80, props_offset: 741, props_len: 4 }, BlockSchema { base: 11594, count: 4, props_offset: 745, props_len: 1 }, BlockSchema { base: 11598, count: 1, props_offset: 746, props_len: 0 },
    BlockSchema { base: 11599, count: 8, props_offset: 746, props_len: 3 }, BlockSchema { base: 11607, count: 1, props_offset: 749, props_len: 0 }, BlockSchema { base: 11608, count: 3, props_offset: 749, props_len: 1 }, BlockSchema { base: 11611, count: 1, props_offset: 750, props_len: 0 },
    BlockSchema { base: 11612, count: 3, props_offset: 750, props_len: 1 }, BlockSchema { base: 11615, count: 1, props_offset: 751, props_len: 0 }, BlockSchema { base: 11616, count: 8, props_offset: 751, props_len: 2 }, BlockSchema { base: 11624, count: 1, props_offset: 753, props_len: 0 },
    BlockSchema { base: 11625, count: 1, props_offset: 753, props_len: 0 }, BlockSchema { base: 11626, count: 2, props_offset: 753, props_len: 1 }, BlockSchema { base: 11628, count: 12, props_offset: 754, props_len: 2 }, BlockSchema { base: 11640, count: 8, props_offset: 756, props_len: 2 },
    BlockSchema { base: 11648, count: 80, props_offset: 758, props_len: 4 }, BlockSchema { base: 11728, count: 1, props_offset: 762, props_len: 0 }, BlockSchema { base: 11729, count: 1, props_offset: 762, props_len: 0 }, BlockSchema { base: 11730, count: 8, props_offset: 762, props_len: 2 },
    BlockSchema { base: 11738, count: 16, props_offset: 764, props_len: 3 }, BlockSchema { base: 11754, count: 128, props_offset: 767, props_len: 7 }, BlockSchema { base: 11882, count: 1, props_offset: 774, props_len: 0 }, BlockSchema { base: 11883, count: 80, props_offset: 774, props_len: 4 },
    BlockSchema { base: 11963, count: 80, props_offset: 778, props_len: 4 }, BlockSchema { base: 12043, count: 80, props_offset: 782, props_len: 4 }, BlockSchema { base: 12123, count: 12, props_offset: 786, props_len: 2 }, BlockSchema { base: 12135, count: 1, props_offset: 788, props_len: 0 },
    BlockSchema { base: 12136, count: 324, props_offset: 788, props_len: 6 }, BlockSchema { base: 12460, count: 324, props_offset: 794, props_len: 6 }, BlockSchema { base: 12784, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12785, count: 1, props_offset: 800, props_len: 0 },
    BlockSchema { base: 12786, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12787, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12788, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12789, count: 1, props_offset: 800, props_len: 0 },
    BlockSchema { base: 12790, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12791, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12792, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12793, count: 1, props_offset: 800, props_len: 0 },
    BlockSchema { base: 12794, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12795, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12796, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12797, count: 1, props_offset: 800, props_len: 0 },
    BlockSchema { base: 12798, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12799, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12800, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12801, count: 1, props_offset: 800, props_len: 0 },
    BlockSchema { base: 12802, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12803, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12804, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12805, count: 1, props_offset: 800, props_len: 0 },
    BlockSchema { base: 12806, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12807, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12808, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12809, count: 1, props_offset: 800, props_len: 0 },
    BlockSchema { base: 12810, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12811, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12812, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12813, count: 1, props_offset: 800, props_len: 0 },
    BlockSchema { base: 12814, count: 1, props_offset: 800, props_len: 0 }, BlockSchema { base: 12815, count: 8, props_offset: 800, props_len: 1 }, BlockSchema { base: 12823, count: 8, props_offset: 801, props_len: 1 }, BlockSchema { base: 12831, count: 24, props_offset: 802, props_len: 3 },
    BlockSchema { base: 12855, count: 24, props_offset: 805, props_len: 3 }, BlockSchema { base: 12879, count: 24, props_offset: 808, props_len: 3 }, BlockSchema { base: 12903, count: 24, props_offset: 811, props_len: 3 }, BlockSchema { base: 12927, count: 24, props_offset: 814, props_len: 3 },
    BlockSchema { base: 12951, count: 24, props_offset: 817, props_len: 3 }, BlockSchema { base: 12975, count: 24, props_offset: 820, props_len: 3 }, BlockSchema { base: 12999, count: 24, props_offset: 823, props_len: 3 }, BlockSchema { base: 13023, count: 24, props_offset: 826, props_len: 3 },
    BlockSchema { base: 13047, count: 24, props_offset: 829, props_len: 3 }, BlockSchema { base: 13071, count: 24, props_offset: 832, props_len: 3 }, BlockSchema { base: 13095, count: 32, props_offset: 835, props_len: 2 }, BlockSchema { base: 13127, count: 8, props_offset: 837, props_len: 2 },
    BlockSchema { base: 13135, count: 32, props_offset: 839, props_len: 2 }, BlockSchema { base: 13167, count: 8, props_offset: 841, props_len: 2 }, BlockSchema { base: 13175, count: 32, props_offset: 843, props_len: 2 }, BlockSchema { base: 13207, count: 8, props_offset: 845, props_len: 2 },
    BlockSchema { base: 13215, count: 32, props_offset: 847, props_len: 2 }, BlockSchema { base: 13247, count: 8, props_offset: 849, props_len: 2 }, BlockSchema { base: 13255, count: 32, props_offset: 851, props_len: 2 }, BlockSchema { base: 13287, count: 8, props_offset: 853, props_len: 2 },
    BlockSchema { base: 13295, count: 32, props_offset: 855, props_len: 2 }, BlockSchema { base: 13327, count: 8, props_offset: 857, props_len: 2 }, BlockSchema { base: 13335, count: 32, props_offset: 859, props_len: 2 }, BlockSchema { base: 13367, count: 8, props_offset: 861, props_len: 2 },
    BlockSchema { base: 13375, count: 4, props_offset: 863, props_len: 1 }, BlockSchema { base: 13379, count: 4, props_offset: 864, props_len: 1 }, BlockSchema { base: 13383, count: 4, props_offset: 865, props_len: 1 }, BlockSchema { base: 13387, count: 24, props_offset: 866, props_len: 3 },
    BlockSchema { base: 13411, count: 16, props_offset: 869, props_len: 1 }, BlockSchema { base: 13427, count: 16, props_offset: 870, props_len: 1 }, BlockSchema { base: 13443, count: 16, props_offset: 871, props_len: 3 }, BlockSchema { base: 13459, count: 32, props_offset: 874, props_len: 2 },
    BlockSchema { base: 13491, count: 1, props_offset: 876, props_len: 0 }, BlockSchema { base: 13492, count: 1, props_offset: 876, props_len: 0 }, BlockSchema { base: 13493, count: 10, props_offset: 876, props_len: 2 }, BlockSchema { base: 13503, count: 1, props_offset: 878, props_len: 0 },
    BlockSchema { base: 13504, count: 1, props_offset: 878, props_len: 0 }, BlockSchema { base: 13505, count: 3, props_offset: 878, props_len: 1 }, BlockSchema { base: 13508, count: 80, props_offset: 879, props_len: 4 }, BlockSchema { base: 13588, count: 24, props_offset: 883, props_len: 3 },
    BlockSchema { base: 13612, count: 12, props_offset: 886, props_len: 2 }, BlockSchema { base: 13624, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13625, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13626, count: 1, props_offset: 888, props_len: 0 },
    BlockSchema { base: 13627, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13628, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13629, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13630, count: 1, props_offset: 888, props_len: 0 },
    BlockSchema { base: 13631, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13632, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13633, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13634, count: 1, props_offset: 888, props_len: 0 },
    BlockSchema { base: 13635, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13636, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13637, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13638, count: 1, props_offset: 888, props_len: 0 },
    BlockSchema { base: 13639, count: 1, props_offset: 888, props_len: 0 }, BlockSchema { base: 13640, count: 32, props_offset: 888, props_len: 5 }, BlockSchema { base: 13672, count: 32, props_offset: 893, props_len: 5 }, BlockSchema { base: 13704, count: 32, props_offset: 898, props_len: 5 },
    BlockSchema { base: 13736, count: 32, props_offset: 903, props_len: 5 }, BlockSchema { base: 13768, count: 32, props_offset: 908, props_len: 5 }, BlockSchema { base: 13800, count: 32, props_offset: 913, props_len: 5 }, BlockSchema { base: 13832, count: 32, props_offset: 918, props_len: 5 },
    BlockSchema { base: 13864, count: 32, props_offset: 923, props_len: 5 }, BlockSchema { base: 13896, count: 32, props_offset: 928, props_len: 5 }, BlockSchema { base: 13928, count: 32, props_offset: 933, props_len: 5 }, BlockSchema { base: 13960, count: 32, props_offset: 938, props_len: 5 },
    BlockSchema { base: 13992, count: 32, props_offset: 943, props_len: 5 }, BlockSchema { base: 14024, count: 32, props_offset: 948, props_len: 5 }, BlockSchema { base: 14056, count: 32, props_offset: 953, props_len: 5 }, BlockSchema { base: 14088, count: 32, props_offset: 958, props_len: 5 },
    BlockSchema { base: 14120, count: 32, props_offset: 963, props_len: 5 }, BlockSchema { base: 14152, count: 80, props_offset: 968, props_len: 4 }, BlockSchema { base: 14232, count: 80, props_offset: 972, props_len: 4 }, BlockSchema { base: 14312, count: 80, props_offset: 976, props_len: 4 },
    BlockSchema { base: 14392, count: 80, props_offset: 980, props_len: 4 }, BlockSchema { base: 14472, count: 80, props_offset: 984, props_len: 4 }, BlockSchema { base: 14552, count: 80, props_offset: 988, props_len: 4 }, BlockSchema { base: 14632, count: 80, props_offset: 992, props_len: 4 },
    BlockSchema { base: 14712, count: 80, props_offset: 996, props_len: 4 }, BlockSchema { base: 14792, count: 1, props_offset: 1000, props_len: 0 }, BlockSchema { base: 14793, count: 2, props_offset: 1000, props_len: 1 }, BlockSchema { base: 14795, count: 32, props_offset: 1001, props_len: 2 },
    BlockSchema { base: 14827, count: 64, props_offset: 1003, props_len: 5 }, BlockSchema { base: 14891, count: 1, props_offset: 1008, props_len: 0 }, BlockSchema { base: 14892, count: 1, props_offset: 1008, props_len: 0 }, BlockSchema { base: 14893, count: 1, props_offset: 1008, props_len: 0 },
    BlockSchema { base: 14894, count: 80, props_offset: 1008, props_len: 4 }, BlockSchema { base: 14974, count: 80, props_offset: 1012, props_len: 4 }, BlockSchema { base: 15054, count: 80, props_offset: 1016, props_len: 4 }, BlockSchema { base: 15134, count: 6, props_offset: 1020, props_len: 2 },
    BlockSchema { base: 15140, count: 6, props_offset: 1022, props_len: 2 }, BlockSchema { base: 15146, count: 6, props_offset: 1024, props_len: 2 }, BlockSchema { base: 15152, count: 1, props_offset: 1026, props_len: 0 }, BlockSchema { base: 15153, count: 3, props_offset: 1026, props_len: 1 },
    BlockSchema { base: 15156, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15157, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15158, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15159, count: 1, props_offset: 1027, props_len: 0 },
    BlockSchema { base: 15160, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15161, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15162, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15163, count: 1, props_offset: 1027, props_len: 0 },
    BlockSchema { base: 15164, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15165, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15166, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15167, count: 1, props_offset: 1027, props_len: 0 },
    BlockSchema { base: 15168, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15169, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15170, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15171, count: 1, props_offset: 1027, props_len: 0 },
    BlockSchema { base: 15172, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15173, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15174, count: 1, props_offset: 1027, props_len: 0 }, BlockSchema { base: 15175, count: 1, props_offset: 1027, props_len: 0 },
    BlockSchema { base: 15176, count: 6, props_offset: 1027, props_len: 2 }, BlockSchema { base: 15182, count: 80, props_offset: 1029, props_len: 4 }, BlockSchema { base: 15262, count: 324, props_offset: 1033, props_len: 6 }, BlockSchema { base: 15586, count: 1, props_offset: 1039, props_len: 0 },
    BlockSchema { base: 15587, count: 2, props_offset: 1039, props_len: 1 }, BlockSchema { base: 15589, count: 2, props_offset: 1040, props_len: 1 }, BlockSchema { base: 15591, count: 2, props_offset: 1041, props_len: 1 }, BlockSchema { base: 15593, count: 2, props_offset: 1042, props_len: 1 },
    BlockSchema { base: 15595, count: 2, props_offset: 1043, props_len: 1 }, BlockSchema { base: 15597, count: 2, props_offset: 1044, props_len: 1 }, BlockSchema { base: 15599, count: 16, props_offset: 1045, props_len: 1 }, BlockSchema { base: 15615, count: 16, props_offset: 1046, props_len: 1 },
    BlockSchema { base: 15631, count: 16, props_offset: 1047, props_len: 1 }, BlockSchema { base: 15647, count: 16, props_offset: 1048, props_len: 1 }, BlockSchema { base: 15663, count: 16, props_offset: 1049, props_len: 1 }, BlockSchema { base: 15679, count: 16, props_offset: 1050, props_len: 1 },
    BlockSchema { base: 15695, count: 16, props_offset: 1051, props_len: 1 }, BlockSchema { base: 15711, count: 16, props_offset: 1052, props_len: 1 }, BlockSchema { base: 15727, count: 16, props_offset: 1053, props_len: 1 }, BlockSchema { base: 15743, count: 16, props_offset: 1054, props_len: 1 },
    BlockSchema { base: 15759, count: 16, props_offset: 1055, props_len: 1 }, BlockSchema { base: 15775, count: 16, props_offset: 1056, props_len: 1 }, BlockSchema { base: 15791, count: 16, props_offset: 1057, props_len: 1 }, BlockSchema { base: 15807, count: 16, props_offset: 1058, props_len: 1 },
    BlockSchema { base: 15823, count: 16, props_offset: 1059, props_len: 1 }, BlockSchema { base: 15839, count: 16, props_offset: 1060, props_len: 1 }, BlockSchema { base: 15855, count: 4, props_offset: 1061, props_len: 1 }, BlockSchema { base: 15859, count: 4, props_offset: 1062, props_len: 1 },
    BlockSchema { base: 15863, count: 4, props_offset: 1063, props_len: 1 }, BlockSchema { base: 15867, count: 4, props_offset: 1064, props_len: 1 }, BlockSchema { base: 15871, count: 4, props_offset: 1065, props_len: 1 }, BlockSchema { base: 15875, count: 4, props_offset: 1066, props_len: 1 },
    BlockSchema { base: 15879, count: 4, props_offset: 1067, props_len: 1 }, BlockSchema { base: 15883, count: 4, props_offset: 1068, props_len: 1 }, BlockSchema { base: 15887, count: 4, props_offset: 1069, props_len: 1 }, BlockSchema { base: 15891, count: 4, props_offset: 1070, props_len: 1 },
    BlockSchema { base: 15895, count: 4, props_offset: 1071, props_len: 1 }, BlockSchema { base: 15899, count: 4, props_offset: 1072, props_len: 1 }, BlockSchema { base: 15903, count: 4, props_offset: 1073, props_len: 1 }, BlockSchema { base: 15907, count: 4, props_offset: 1074, props_len: 1 },
    BlockSchema { base: 15911, count: 4, props_offset: 1075, props_len: 1 }, BlockSchema { base: 15915, count: 4, props_offset: 1076, props_len: 1 }, BlockSchema { base: 15919, count: 1, props_offset: 1077, props_len: 0 }, BlockSchema { base: 15920, count: 1, props_offset: 1077, props_len: 0 },
    BlockSchema { base: 15921, count: 1, props_offset: 1077, props_len: 0 }, BlockSchema { base: 15922, count: 80, props_offset: 1077, props_len: 4 }, BlockSchema { base: 16002, count: 6, props_offset: 1081, props_len: 2 }, BlockSchema { base: 16008, count: 6, props_offset: 1083, props_len: 2 },
    BlockSchema { base: 16014, count: 6, props_offset: 1085, props_len: 2 }, BlockSchema { base: 16020, count: 6, props_offset: 1087, props_len: 2 }, BlockSchema { base: 16026, count: 6, props_offset: 1089, props_len: 2 }, BlockSchema { base: 16032, count: 6, props_offset: 1091, props_len: 2 },
    BlockSchema { base: 16038, count: 6, props_offset: 1093, props_len: 2 }, BlockSchema { base: 16044, count: 6, props_offset: 1095, props_len: 2 }, BlockSchema { base: 16050, count: 6, props_offset: 1097, props_len: 2 }, BlockSchema { base: 16056, count: 6, props_offset: 1099, props_len: 2 },
    BlockSchema { base: 16062, count: 6, props_offset: 1101, props_len: 2 }, BlockSchema { base: 16068, count: 6, props_offset: 1103, props_len: 2 }, BlockSchema { base: 16074, count: 6, props_offset: 1105, props_len: 2 }, BlockSchema { base: 16080, count: 6, props_offset: 1107, props_len: 2 },
    BlockSchema { base: 16086, count: 6, props_offset: 1109, props_len: 2 }, BlockSchema { base: 16092, count: 6, props_offset: 1111, props_len: 2 }, BlockSchema { base: 16098, count: 6, props_offset: 1113, props_len: 2 }, BlockSchema { base: 16104, count: 6, props_offset: 1115, props_len: 2 },
    BlockSchema { base: 16110, count: 6, props_offset: 1117, props_len: 2 }, BlockSchema { base: 16116, count: 6, props_offset: 1119, props_len: 2 }, BlockSchema { base: 16122, count: 6, props_offset: 1121, props_len: 2 }, BlockSchema { base: 16128, count: 6, props_offset: 1123, props_len: 2 },
    BlockSchema { base: 16134, count: 6, props_offset: 1125, props_len: 2 }, BlockSchema { base: 16140, count: 6, props_offset: 1127, props_len: 2 }, BlockSchema { base: 16146, count: 1, props_offset: 1129, props_len: 0 }, BlockSchema { base: 16147, count: 6, props_offset: 1129, props_len: 2 },
    BlockSchema { base: 16153, count: 1, props_offset: 1131, props_len: 0 }, BlockSchema { base: 16154, count: 1, props_offset: 1131, props_len: 0 }, BlockSchema { base: 16155, count: 1, props_offset: 1131, props_len: 0 }, BlockSchema { base: 16156, count: 32, props_offset: 1131, props_len: 4 },
    BlockSchema { base: 16188, count: 32, props_offset: 1135, props_len: 4 }, BlockSchema { base: 16220, count: 32, props_offset: 1139, props_len: 4 }, BlockSchema { base: 16252, count: 32, props_offset: 1143, props_len: 4 }, BlockSchema { base: 16284, count: 32, props_offset: 1147, props_len: 4 },
    BlockSchema { base: 16316, count: 32, props_offset: 1151, props_len: 4 }, BlockSchema { base: 16348, count: 32, props_offset: 1155, props_len: 4 }, BlockSchema { base: 16380, count: 32, props_offset: 1159, props_len: 4 }, BlockSchema { base: 16412, count: 32, props_offset: 1163, props_len: 4 },
    BlockSchema { base: 16444, count: 32, props_offset: 1167, props_len: 4 }, BlockSchema { base: 16476, count: 32, props_offset: 1171, props_len: 5 }, BlockSchema { base: 16508, count: 32, props_offset: 1176, props_len: 5 }, BlockSchema { base: 16540, count: 32, props_offset: 1181, props_len: 5 },
    BlockSchema { base: 16572, count: 32, props_offset: 1186, props_len: 5 }, BlockSchema { base: 16604, count: 32, props_offset: 1191, props_len: 5 }, BlockSchema { base: 16636, count: 32, props_offset: 1196, props_len: 5 }, BlockSchema { base: 16668, count: 32, props_offset: 1201, props_len: 5 },
    BlockSchema { base: 16700, count: 32, props_offset: 1206, props_len: 5 }, BlockSchema { base: 16732, count: 32, props_offset: 1211, props_len: 5 }, BlockSchema { base: 16764, count: 32, props_offset: 1216, props_len: 5 }, BlockSchema { base: 16796, count: 64, props_offset: 1221, props_len: 5 },
    BlockSchema { base: 16860, count: 64, props_offset: 1226, props_len: 5 }, BlockSchema { base: 16924, count: 64, props_offset: 1231, props_len: 5 }, BlockSchema { base: 16988, count: 64, props_offset: 1236, props_len: 5 }, BlockSchema { base: 17052, count: 64, props_offset: 1241, props_len: 5 },
    BlockSchema { base: 17116, count: 64, props_offset: 1246, props_len: 5 }, BlockSchema { base: 17180, count: 64, props_offset: 1251, props_len: 5 }, BlockSchema { base: 17244, count: 64, props_offset: 1256, props_len: 5 }, BlockSchema { base: 17308, count: 64, props_offset: 1261, props_len: 5 },
    BlockSchema { base: 17372, count: 64, props_offset: 1266, props_len: 5 }, BlockSchema { base: 17436, count: 6, props_offset: 1271, props_len: 1 }, BlockSchema { base: 17442, count: 64, props_offset: 1272, props_len: 6 }, BlockSchema { base: 17506, count: 6, props_offset: 1278, props_len: 1 },
    BlockSchema { base: 17512, count: 1, props_offset: 1279, props_len: 0 }, BlockSchema { base: 17513, count: 6, props_offset: 1279, props_len: 2 }, BlockSchema { base: 17519, count: 3, props_offset: 1281, props_len: 1 }, BlockSchema { base: 17522, count: 80, props_offset: 1282, props_len: 4 },
    BlockSchema { base: 17602, count: 1, props_offset: 1286, props_len: 0 }, BlockSchema { base: 17603, count: 2, props_offset: 1286, props_len: 1 }, BlockSchema { base: 17605, count: 10, props_offset: 1287, props_len: 2 }, BlockSchema { base: 17615, count: 2, props_offset: 1289, props_len: 1 },
    BlockSchema { base: 17617, count: 4, props_offset: 1290, props_len: 1 }, BlockSchema { base: 17621, count: 1, props_offset: 1291, props_len: 0 }, BlockSchema { base: 17622, count: 1, props_offset: 1291, props_len: 0 }, BlockSchema { base: 17623, count: 12, props_offset: 1291, props_len: 2 },
    BlockSchema { base: 17635, count: 12, props_offset: 1293, props_len: 2 }, BlockSchema { base: 17647, count: 4, props_offset: 1295, props_len: 1 }, BlockSchema { base: 17651, count: 4, props_offset: 1296, props_len: 1 }, BlockSchema { base: 17655, count: 1, props_offset: 1297, props_len: 0 },
    BlockSchema { base: 17656, count: 1, props_offset: 1297, props_len: 0 }, BlockSchema { base: 17657, count: 1, props_offset: 1297, props_len: 0 }, BlockSchema { base: 17658, count: 3, props_offset: 1297, props_len: 1 }, BlockSchema { base: 17661, count: 1, props_offset: 1298, props_len: 0 },
    BlockSchema { base: 17662, count: 12, props_offset: 1298, props_len: 2 }, BlockSchema { base: 17674, count: 6, props_offset: 1300, props_len: 1 }, BlockSchema { base: 17680, count: 6, props_offset: 1301, props_len: 1 }, BlockSchema { base: 17686, count: 6, props_offset: 1302, props_len: 1 },
    BlockSchema { base: 17692, count: 6, props_offset: 1303, props_len: 1 }, BlockSchema { base: 17698, count: 6, props_offset: 1304, props_len: 1 }, BlockSchema { base: 17704, count: 6, props_offset: 1305, props_len: 1 }, BlockSchema { base: 17710, count: 6, props_offset: 1306, props_len: 1 },
    BlockSchema { base: 17716, count: 6, props_offset: 1307, props_len: 1 }, BlockSchema { base: 17722, count: 6, props_offset: 1308, props_len: 1 }, BlockSchema { base: 17728, count: 6, props_offset: 1309, props_len: 1 }, BlockSchema { base: 17734, count: 6, props_offset: 1310, props_len: 1 },
    BlockSchema { base: 17740, count: 6, props_offset: 1311, props_len: 1 }, BlockSchema { base: 17746, count: 6, props_offset: 1312, props_len: 1 }, BlockSchema { base: 17752, count: 6, props_offset: 1313, props_len: 1 }, BlockSchema { base: 17758, count: 6, props_offset: 1314, props_len: 1 },
    BlockSchema { base: 17764, count: 6, props_offset: 1315, props_len: 1 }, BlockSchema { base: 17770, count: 6, props_offset: 1316, props_len: 1 }, BlockSchema { base: 17776, count: 4, props_offset: 1317, props_len: 1 }, BlockSchema { base: 17780, count: 4, props_offset: 1318, props_len: 1 },
    BlockSchema { base: 17784, count: 4, props_offset: 1319, props_len: 1 }, BlockSchema { base: 17788, count: 4, props_offset: 1320, props_len: 1 }, BlockSchema { base: 17792, count: 4, props_offset: 1321, props_len: 1 }, BlockSchema { base: 17796, count: 4, props_offset: 1322, props_len: 1 },
    BlockSchema { base: 17800, count: 4, props_offset: 1323, props_len: 1 }, BlockSchema { base: 17804, count: 4, props_offset: 1324, props_len: 1 }, BlockSchema { base: 17808, count: 4, props_offset: 1325, props_len: 1 }, BlockSchema { base: 17812, count: 4, props_offset: 1326, props_len: 1 },
    BlockSchema { base: 17816, count: 4, props_offset: 1327, props_len: 1 }, BlockSchema { base: 17820, count: 4, props_offset: 1328, props_len: 1 }, BlockSchema { base: 17824, count: 4, props_offset: 1329, props_len: 1 }, BlockSchema { base: 17828, count: 4, props_offset: 1330, props_len: 1 },
    BlockSchema { base: 17832, count: 4, props_offset: 1331, props_len: 1 }, BlockSchema { base: 17836, count: 4, props_offset: 1332, props_len: 1 }, BlockSchema { base: 17840, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17841, count: 1, props_offset: 1333, props_len: 0 },
    BlockSchema { base: 17842, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17843, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17844, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17845, count: 1, props_offset: 1333, props_len: 0 },
    BlockSchema { base: 17846, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17847, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17848, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17849, count: 1, props_offset: 1333, props_len: 0 },
    BlockSchema { base: 17850, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17851, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17852, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17853, count: 1, props_offset: 1333, props_len: 0 },
    BlockSchema { base: 17854, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17855, count: 1, props_offset: 1333, props_len: 0 }, BlockSchema { base: 17856, count: 80, props_offset: 1333, props_len: 4 }, BlockSchema { base: 17936, count: 80, props_offset: 1337, props_len: 4 },
    BlockSchema { base: 18016, count: 80, props_offset: 1341, props_len: 4 }, BlockSchema { base: 18096, count: 80, props_offset: 1345, props_len: 4 }, BlockSchema { base: 18176, count: 80, props_offset: 1349, props_len: 4 }, BlockSchema { base: 18256, count: 80, props_offset: 1353, props_len: 4 },
    BlockSchema { base: 18336, count: 80, props_offset: 1357, props_len: 4 }, BlockSchema { base: 18416, count: 80, props_offset: 1361, props_len: 4 }, BlockSchema { base: 18496, count: 80, props_offset: 1365, props_len: 4 }, BlockSchema { base: 18576, count: 80, props_offset: 1369, props_len: 4 },
    BlockSchema { base: 18656, count: 80, props_offset: 1373, props_len: 4 }, BlockSchema { base: 18736, count: 80, props_offset: 1377, props_len: 4 }, BlockSchema { base: 18816, count: 80, props_offset: 1381, props_len: 4 }, BlockSchema { base: 18896, count: 80, props_offset: 1385, props_len: 4 },
    BlockSchema { base: 18976, count: 80, props_offset: 1389, props_len: 4 }, BlockSchema { base: 19056, count: 80, props_offset: 1393, props_len: 4 }, BlockSchema { base: 19136, count: 6, props_offset: 1397, props_len: 2 }, BlockSchema { base: 19142, count: 6, props_offset: 1399, props_len: 2 },
    BlockSchema { base: 19148, count: 6, props_offset: 1401, props_len: 2 }, BlockSchema { base: 19154, count: 6, props_offset: 1403, props_len: 2 }, BlockSchema { base: 19160, count: 6, props_offset: 1405, props_len: 2 }, BlockSchema { base: 19166, count: 6, props_offset: 1407, props_len: 2 },
    BlockSchema { base: 19172, count: 6, props_offset: 1409, props_len: 2 }, BlockSchema { base: 19178, count: 6, props_offset: 1411, props_len: 2 }, BlockSchema { base: 19184, count: 6, props_offset: 1413, props_len: 2 }, BlockSchema { base: 19190, count: 6, props_offset: 1415, props_len: 2 },
    BlockSchema { base: 19196, count: 6, props_offset: 1417, props_len: 2 }, BlockSchema { base: 19202, count: 6, props_offset: 1419, props_len: 2 }, BlockSchema { base: 19208, count: 6, props_offset: 1421, props_len: 2 }, BlockSchema { base: 19214, count: 6, props_offset: 1423, props_len: 2 },
    BlockSchema { base: 19220, count: 6, props_offset: 1425, props_len: 2 }, BlockSchema { base: 19226, count: 6, props_offset: 1427, props_len: 2 }, BlockSchema { base: 19232, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19233, count: 1, props_offset: 1429, props_len: 0 },
    BlockSchema { base: 19234, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19235, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19236, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19237, count: 1, props_offset: 1429, props_len: 0 },
    BlockSchema { base: 19238, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19239, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19240, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19241, count: 1, props_offset: 1429, props_len: 0 },
    BlockSchema { base: 19242, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19243, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19244, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19245, count: 1, props_offset: 1429, props_len: 0 },
    BlockSchema { base: 19246, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19247, count: 1, props_offset: 1429, props_len: 0 }, BlockSchema { base: 19248, count: 26, props_offset: 1429, props_len: 1 }, BlockSchema { base: 19274, count: 1, props_offset: 1430, props_len: 0 },
    BlockSchema { base: 19275, count: 1, props_offset: 1430, props_len: 0 }, BlockSchema { base: 19276, count: 12, props_offset: 1430, props_len: 2 }, BlockSchema { base: 19288, count: 3, props_offset: 1432, props_len: 1 }, BlockSchema { base: 19291, count: 32, props_offset: 1433, props_len: 3 },
    BlockSchema { base: 19323, count: 1, props_offset: 1436, props_len: 0 }, BlockSchema { base: 19324, count: 1, props_offset: 1436, props_len: 0 }, BlockSchema { base: 19325, count: 1, props_offset: 1436, props_len: 0 }, BlockSchema { base: 19326, count: 1, props_offset: 1436, props_len: 0 },
    BlockSchema { base: 19327, count: 1, props_offset: 1436, props_len: 0 }, BlockSchema { base: 19328, count: 1, props_offset: 1436, props_len: 0 }, BlockSchema { base: 19329, count: 1, props_offset: 1436, props_len: 0 }, BlockSchema { base: 19330, count: 1, props_offset: 1436, props_len: 0 },
    BlockSchema { base: 19331, count: 1, props_offset: 1436, props_len: 0 }, BlockSchema { base: 19332, count: 1, props_offset: 1436, props_len: 0 }, BlockSchema { base: 19333, count: 2, props_offset: 1436, props_len: 1 }, BlockSchema { base: 19335, count: 2, props_offset: 1437, props_len: 1 },
    BlockSchema { base: 19337, count: 2, props_offset: 1438, props_len: 1 }, BlockSchema { base: 19339, count: 2, props_offset: 1439, props_len: 1 }, BlockSchema { base: 19341, count: 2, props_offset: 1440, props_len: 1 }, BlockSchema { base: 19343, count: 2, props_offset: 1441, props_len: 1 },
    BlockSchema { base: 19345, count: 2, props_offset: 1442, props_len: 1 }, BlockSchema { base: 19347, count: 2, props_offset: 1443, props_len: 1 }, BlockSchema { base: 19349, count: 2, props_offset: 1444, props_len: 1 }, BlockSchema { base: 19351, count: 2, props_offset: 1445, props_len: 1 },
    BlockSchema { base: 19353, count: 2, props_offset: 1446, props_len: 1 }, BlockSchema { base: 19355, count: 2, props_offset: 1447, props_len: 1 }, BlockSchema { base: 19357, count: 2, props_offset: 1448, props_len: 1 }, BlockSchema { base: 19359, count: 2, props_offset: 1449, props_len: 1 },
    BlockSchema { base: 19361, count: 2, props_offset: 1450, props_len: 1 }, BlockSchema { base: 19363, count: 2, props_offset: 1451, props_len: 1 }, BlockSchema { base: 19365, count: 2, props_offset: 1452, props_len: 1 }, BlockSchema { base: 19367, count: 2, props_offset: 1453, props_len: 1 },
    BlockSchema { base: 19369, count: 2, props_offset: 1454, props_len: 1 }, BlockSchema { base: 19371, count: 2, props_offset: 1455, props_len: 1 }, BlockSchema { base: 19373, count: 8, props_offset: 1456, props_len: 2 }, BlockSchema { base: 19381, count: 8, props_offset: 1458, props_len: 2 },
    BlockSchema { base: 19389, count: 8, props_offset: 1460, props_len: 2 }, BlockSchema { base: 19397, count: 8, props_offset: 1462, props_len: 2 }, BlockSchema { base: 19405, count: 8, props_offset: 1464, props_len: 2 }, BlockSchema { base: 19413, count: 8, props_offset: 1466, props_len: 2 },
    BlockSchema { base: 19421, count: 8, props_offset: 1468, props_len: 2 }, BlockSchema { base: 19429, count: 8, props_offset: 1470, props_len: 2 }, BlockSchema { base: 19437, count: 8, props_offset: 1472, props_len: 2 }, BlockSchema { base: 19445, count: 8, props_offset: 1474, props_len: 2 },
    BlockSchema { base: 19453, count: 8, props_offset: 1476, props_len: 2 }, BlockSchema { base: 19461, count: 1, props_offset: 1478, props_len: 0 }, BlockSchema { base: 19462, count: 2, props_offset: 1478, props_len: 1 }, BlockSchema { base: 19464, count: 1, props_offset: 1479, props_len: 0 },
    BlockSchema { base: 19465, count: 12, props_offset: 1479, props_len: 3 }, BlockSchema { base: 19477, count: 1, props_offset: 1482, props_len: 0 }, BlockSchema { base: 19478, count: 1, props_offset: 1482, props_len: 0 }, BlockSchema { base: 19479, count: 1, props_offset: 1482, props_len: 0 },
    BlockSchema { base: 19480, count: 2, props_offset: 1482, props_len: 1 }, BlockSchema { base: 19482, count: 80, props_offset: 1483, props_len: 4 }, BlockSchema { base: 19562, count: 80, props_offset: 1487, props_len: 4 }, BlockSchema { base: 19642, count: 80, props_offset: 1491, props_len: 4 },
    BlockSchema { base: 19722, count: 80, props_offset: 1495, props_len: 4 }, BlockSchema { base: 19802, count: 80, props_offset: 1499, props_len: 4 }, BlockSchema { base: 19882, count: 80, props_offset: 1503, props_len: 4 }, BlockSchema { base: 19962, count: 80, props_offset: 1507, props_len: 4 },
    BlockSchema { base: 20042, count: 80, props_offset: 1511, props_len: 4 }, BlockSchema { base: 20122, count: 80, props_offset: 1515, props_len: 4 }, BlockSchema { base: 20202, count: 80, props_offset: 1519, props_len: 4 }, BlockSchema { base: 20282, count: 80, props_offset: 1523, props_len: 4 },
    BlockSchema { base: 20362, count: 80, props_offset: 1527, props_len: 4 }, BlockSchema { base: 20442, count: 80, props_offset: 1531, props_len: 4 }, BlockSchema { base: 20522, count: 80, props_offset: 1535, props_len: 4 }, BlockSchema { base: 20602, count: 6, props_offset: 1539, props_len: 2 },
    BlockSchema { base: 20608, count: 6, props_offset: 1541, props_len: 2 }, BlockSchema { base: 20614, count: 6, props_offset: 1543, props_len: 2 }, BlockSchema { base: 20620, count: 6, props_offset: 1545, props_len: 2 }, BlockSchema { base: 20626, count: 6, props_offset: 1547, props_len: 2 },
    BlockSchema { base: 20632, count: 6, props_offset: 1549, props_len: 2 }, BlockSchema { base: 20638, count: 6, props_offset: 1551, props_len: 2 }, BlockSchema { base: 20644, count: 6, props_offset: 1553, props_len: 2 }, BlockSchema { base: 20650, count: 6, props_offset: 1555, props_len: 2 },
    BlockSchema { base: 20656, count: 6, props_offset: 1557, props_len: 2 }, BlockSchema { base: 20662, count: 6, props_offset: 1559, props_len: 2 }, BlockSchema { base: 20668, count: 6, props_offset: 1561, props_len: 2 }, BlockSchema { base: 20674, count: 6, props_offset: 1563, props_len: 2 },
    BlockSchema { base: 20680, count: 324, props_offset: 1565, props_len: 6 }, BlockSchema { base: 21004, count: 324, props_offset: 1571, props_len: 6 }, BlockSchema { base: 21328, count: 324, props_offset: 1577, props_len: 6 }, BlockSchema { base: 21652, count: 324, props_offset: 1583, props_len: 6 },
    BlockSchema { base: 21976, count: 324, props_offset: 1589, props_len: 6 }, BlockSchema { base: 22300, count: 324, props_offset: 1595, props_len: 6 }, BlockSchema { base: 22624, count: 324, props_offset: 1601, props_len: 6 }, BlockSchema { base: 22948, count: 324, props_offset: 1607, props_len: 6 },
    BlockSchema { base: 23272, count: 324, props_offset: 1613, props_len: 6 }, BlockSchema { base: 23596, count: 324, props_offset: 1619, props_len: 6 }, BlockSchema { base: 23920, count: 324, props_offset: 1625, props_len: 6 }, BlockSchema { base: 24244, count: 324, props_offset: 1631, props_len: 6 },
    BlockSchema { base: 24568, count: 324, props_offset: 1637, props_len: 6 }, BlockSchema { base: 24892, count: 32, props_offset: 1643, props_len: 3 }, BlockSchema { base: 24924, count: 4, props_offset: 1646, props_len: 1 }, BlockSchema { base: 24928, count: 12, props_offset: 1647, props_len: 2 },
    BlockSchema { base: 24940, count: 8, props_offset: 1649, props_len: 2 }, BlockSchema { base: 24948, count: 8, props_offset: 1651, props_len: 2 }, BlockSchema { base: 24956, count: 1, props_offset: 1653, props_len: 0 }, BlockSchema { base: 24957, count: 1, props_offset: 1653, props_len: 0 },
    BlockSchema { base: 24958, count: 12, props_offset: 1653, props_len: 2 }, BlockSchema { base: 24970, count: 16, props_offset: 1655, props_len: 3 }, BlockSchema { base: 24986, count: 1, props_offset: 1658, props_len: 0 }, BlockSchema { base: 24987, count: 4, props_offset: 1658, props_len: 1 },
    BlockSchema { base: 24991, count: 32, props_offset: 1659, props_len: 3 }, BlockSchema { base: 25023, count: 4, props_offset: 1662, props_len: 2 }, BlockSchema { base: 25027, count: 4, props_offset: 1664, props_len: 2 }, BlockSchema { base: 25031, count: 4, props_offset: 1666, props_len: 2 },
    BlockSchema { base: 25035, count: 4, props_offset: 1668, props_len: 2 }, BlockSchema { base: 25039, count: 4, props_offset: 1670, props_len: 2 }, BlockSchema { base: 25043, count: 4, props_offset: 1672, props_len: 2 }, BlockSchema { base: 25047, count: 4, props_offset: 1674, props_len: 2 },
    BlockSchema { base: 25051, count: 4, props_offset: 1676, props_len: 2 }, BlockSchema { base: 25055, count: 4, props_offset: 1678, props_len: 2 }, BlockSchema { base: 25059, count: 4, props_offset: 1680, props_len: 2 }, BlockSchema { base: 25063, count: 32, props_offset: 1682, props_len: 4 },
    BlockSchema { base: 25095, count: 32, props_offset: 1686, props_len: 4 }, BlockSchema { base: 25127, count: 4, props_offset: 1690, props_len: 1 }, BlockSchema { base: 25131, count: 3, props_offset: 1691, props_len: 1 }, BlockSchema { base: 25134, count: 3, props_offset: 1692, props_len: 1 },
    BlockSchema { base: 25137, count: 3, props_offset: 1693, props_len: 1 }, BlockSchema { base: 25140, count: 3, props_offset: 1694, props_len: 1 }, BlockSchema { base: 25143, count: 1, props_offset: 1695, props_len: 0 }, BlockSchema { base: 25144, count: 1, props_offset: 1695, props_len: 0 },
    BlockSchema { base: 25145, count: 1, props_offset: 1695, props_len: 0 }, BlockSchema { base: 25146, count: 1, props_offset: 1695, props_len: 0 }, BlockSchema { base: 25147, count: 1, props_offset: 1695, props_len: 0 }, BlockSchema { base: 25148, count: 3, props_offset: 1695, props_len: 1 },
    BlockSchema { base: 25151, count: 3, props_offset: 1696, props_len: 1 }, BlockSchema { base: 25154, count: 3, props_offset: 1697, props_len: 1 }, BlockSchema { base: 25157, count: 3, props_offset: 1698, props_len: 1 }, BlockSchema { base: 25160, count: 1, props_offset: 1699, props_len: 0 },
    BlockSchema { base: 25161, count: 1, props_offset: 1699, props_len: 0 }, BlockSchema { base: 25162, count: 1, props_offset: 1699, props_len: 0 }, BlockSchema { base: 25163, count: 26, props_offset: 1699, props_len: 1 }, BlockSchema { base: 25189, count: 1, props_offset: 1700, props_len: 0 },
    BlockSchema { base: 25190, count: 26, props_offset: 1700, props_len: 1 }, BlockSchema { base: 25216, count: 1, props_offset: 1701, props_len: 0 }, BlockSchema { base: 25217, count: 1, props_offset: 1701, props_len: 0 }, BlockSchema { base: 25218, count: 1, props_offset: 1701, props_len: 0 },
    BlockSchema { base: 25219, count: 1, props_offset: 1701, props_len: 0 }, BlockSchema { base: 25220, count: 6, props_offset: 1701, props_len: 2 }, BlockSchema { base: 25226, count: 6, props_offset: 1703, props_len: 2 }, BlockSchema { base: 25232, count: 2, props_offset: 1705, props_len: 1 },
    BlockSchema { base: 25234, count: 2, props_offset: 1706, props_len: 1 }, BlockSchema { base: 25236, count: 32, props_offset: 1707, props_len: 5 }, BlockSchema { base: 25268, count: 32, props_offset: 1712, props_len: 5 }, BlockSchema { base: 25300, count: 64, props_offset: 1717, props_len: 5 },
    BlockSchema { base: 25364, count: 64, props_offset: 1722, props_len: 5 }, BlockSchema { base: 25428, count: 32, props_offset: 1727, props_len: 4 }, BlockSchema { base: 25460, count: 32, props_offset: 1731, props_len: 4 }, BlockSchema { base: 25492, count: 80, props_offset: 1735, props_len: 4 },
    BlockSchema { base: 25572, count: 80, props_offset: 1739, props_len: 4 }, BlockSchema { base: 25652, count: 24, props_offset: 1743, props_len: 3 }, BlockSchema { base: 25676, count: 24, props_offset: 1746, props_len: 3 }, BlockSchema { base: 25700, count: 64, props_offset: 1749, props_len: 5 },
    BlockSchema { base: 25764, count: 64, props_offset: 1754, props_len: 5 }, BlockSchema { base: 25828, count: 32, props_offset: 1759, props_len: 2 }, BlockSchema { base: 25860, count: 32, props_offset: 1761, props_len: 2 }, BlockSchema { base: 25892, count: 8, props_offset: 1763, props_len: 2 },
    BlockSchema { base: 25900, count: 8, props_offset: 1765, props_len: 2 }, BlockSchema { base: 25908, count: 4, props_offset: 1767, props_len: 1 }, BlockSchema { base: 25912, count: 12, props_offset: 1768, props_len: 1 }, BlockSchema { base: 25924, count: 4, props_offset: 1769, props_len: 1 },
    BlockSchema { base: 25928, count: 1, props_offset: 1770, props_len: 0 }, BlockSchema { base: 25929, count: 9, props_offset: 1770, props_len: 1 }, BlockSchema { base: 25938, count: 16, props_offset: 1771, props_len: 1 }, BlockSchema { base: 25954, count: 24, props_offset: 1772, props_len: 2 },
    BlockSchema { base: 25978, count: 24, props_offset: 1774, props_len: 2 }, BlockSchema { base: 26002, count: 1, props_offset: 1776, props_len: 0 }, BlockSchema { base: 26003, count: 1, props_offset: 1776, props_len: 0 }, BlockSchema { base: 26004, count: 1, props_offset: 1776, props_len: 0 },
    BlockSchema { base: 26005, count: 1, props_offset: 1776, props_len: 0 }, BlockSchema { base: 26006, count: 1, props_offset: 1776, props_len: 0 }, BlockSchema { base: 26007, count: 5, props_offset: 1776, props_len: 1 }, BlockSchema { base: 26012, count: 1, props_offset: 1777, props_len: 0 },
    BlockSchema { base: 26013, count: 1, props_offset: 1777, props_len: 0 }, BlockSchema { base: 26014, count: 1, props_offset: 1777, props_len: 0 }, BlockSchema { base: 26015, count: 1, props_offset: 1777, props_len: 0 }, BlockSchema { base: 26016, count: 1, props_offset: 1777, props_len: 0 },
    BlockSchema { base: 26017, count: 1, props_offset: 1777, props_len: 0 }, BlockSchema { base: 26018, count: 80, props_offset: 1777, props_len: 4 }, BlockSchema { base: 26098, count: 324, props_offset: 1781, props_len: 6 }, BlockSchema { base: 26422, count: 6, props_offset: 1787, props_len: 2 },
    BlockSchema { base: 26428, count: 1, props_offset: 1789, props_len: 0 }, BlockSchema { base: 26429, count: 1, props_offset: 1789, props_len: 0 }, BlockSchema { base: 26430, count: 1, props_offset: 1789, props_len: 0 }, BlockSchema { base: 26431, count: 1, props_offset: 1789, props_len: 0 },
    BlockSchema { base: 26432, count: 6, props_offset: 1789, props_len: 2 }, BlockSchema { base: 26438, count: 80, props_offset: 1791, props_len: 4 }, BlockSchema { base: 26518, count: 324, props_offset: 1795, props_len: 6 }, BlockSchema { base: 26842, count: 1, props_offset: 1801, props_len: 0 },
    BlockSchema { base: 26843, count: 80, props_offset: 1801, props_len: 4 }, BlockSchema { base: 26923, count: 6, props_offset: 1805, props_len: 2 }, BlockSchema { base: 26929, count: 2, props_offset: 1807, props_len: 1 }, BlockSchema { base: 26931, count: 24, props_offset: 1808, props_len: 3 },
    BlockSchema { base: 26955, count: 324, props_offset: 1811, props_len: 6 }, BlockSchema { base: 27279, count: 1, props_offset: 1817, props_len: 0 }, BlockSchema { base: 27280, count: 1, props_offset: 1817, props_len: 0 }, BlockSchema { base: 27281, count: 1, props_offset: 1817, props_len: 0 },
    BlockSchema { base: 27282, count: 16, props_offset: 1817, props_len: 3 }, BlockSchema { base: 27298, count: 16, props_offset: 1820, props_len: 3 }, BlockSchema { base: 27314, count: 16, props_offset: 1823, props_len: 3 }, BlockSchema { base: 27330, count: 16, props_offset: 1826, props_len: 3 },
    BlockSchema { base: 27346, count: 16, props_offset: 1829, props_len: 3 }, BlockSchema { base: 27362, count: 16, props_offset: 1832, props_len: 3 }, BlockSchema { base: 27378, count: 16, props_offset: 1835, props_len: 3 }, BlockSchema { base: 27394, count: 16, props_offset: 1838, props_len: 3 },
    BlockSchema { base: 27410, count: 16, props_offset: 1841, props_len: 3 }, BlockSchema { base: 27426, count: 16, props_offset: 1844, props_len: 3 }, BlockSchema { base: 27442, count: 16, props_offset: 1847, props_len: 3 }, BlockSchema { base: 27458, count: 16, props_offset: 1850, props_len: 3 },
    BlockSchema { base: 27474, count: 16, props_offset: 1853, props_len: 3 }, BlockSchema { base: 27490, count: 16, props_offset: 1856, props_len: 3 }, BlockSchema { base: 27506, count: 16, props_offset: 1859, props_len: 3 }, BlockSchema { base: 27522, count: 16, props_offset: 1862, props_len: 3 },
    BlockSchema { base: 27538, count: 16, props_offset: 1865, props_len: 3 }, BlockSchema { base: 27554, count: 2, props_offset: 1868, props_len: 1 }, BlockSchema { base: 27556, count: 2, props_offset: 1869, props_len: 1 }, BlockSchema { base: 27558, count: 2, props_offset: 1870, props_len: 1 },
    BlockSchema { base: 27560, count: 2, props_offset: 1871, props_len: 1 }, BlockSchema { base: 27562, count: 2, props_offset: 1872, props_len: 1 }, BlockSchema { base: 27564, count: 2, props_offset: 1873, props_len: 1 }, BlockSchema { base: 27566, count: 2, props_offset: 1874, props_len: 1 },
    BlockSchema { base: 27568, count: 2, props_offset: 1875, props_len: 1 }, BlockSchema { base: 27570, count: 2, props_offset: 1876, props_len: 1 }, BlockSchema { base: 27572, count: 2, props_offset: 1877, props_len: 1 }, BlockSchema { base: 27574, count: 2, props_offset: 1878, props_len: 1 },
    BlockSchema { base: 27576, count: 2, props_offset: 1879, props_len: 1 }, BlockSchema { base: 27578, count: 2, props_offset: 1880, props_len: 1 }, BlockSchema { base: 27580, count: 2, props_offset: 1881, props_len: 1 }, BlockSchema { base: 27582, count: 2, props_offset: 1882, props_len: 1 },
    BlockSchema { base: 27584, count: 2, props_offset: 1883, props_len: 1 }, BlockSchema { base: 27586, count: 2, props_offset: 1884, props_len: 1 }, BlockSchema { base: 27588, count: 1, props_offset: 1885, props_len: 0 }, BlockSchema { base: 27589, count: 12, props_offset: 1885, props_len: 2 },
    BlockSchema { base: 27601, count: 1, props_offset: 1887, props_len: 0 }, BlockSchema { base: 27602, count: 12, props_offset: 1887, props_len: 2 }, BlockSchema { base: 27614, count: 12, props_offset: 1889, props_len: 2 }, BlockSchema { base: 27626, count: 12, props_offset: 1891, props_len: 2 },
    BlockSchema { base: 27638, count: 12, props_offset: 1893, props_len: 2 }, BlockSchema { base: 27650, count: 1, props_offset: 1895, props_len: 0 }, BlockSchema { base: 27651, count: 6, props_offset: 1895, props_len: 2 }, BlockSchema { base: 27657, count: 80, props_offset: 1897, props_len: 4 },
    BlockSchema { base: 27737, count: 324, props_offset: 1901, props_len: 6 }, BlockSchema { base: 28061, count: 1, props_offset: 1907, props_len: 0 }, BlockSchema { base: 28062, count: 6, props_offset: 1907, props_len: 2 }, BlockSchema { base: 28068, count: 80, props_offset: 1909, props_len: 4 },
    BlockSchema { base: 28148, count: 324, props_offset: 1913, props_len: 6 }, BlockSchema { base: 28472, count: 1, props_offset: 1919, props_len: 0 }, BlockSchema { base: 28473, count: 1, props_offset: 1919, props_len: 0 }, BlockSchema { base: 28474, count: 6, props_offset: 1919, props_len: 2 },
    BlockSchema { base: 28480, count: 80, props_offset: 1921, props_len: 4 }, BlockSchema { base: 28560, count: 324, props_offset: 1925, props_len: 6 }, BlockSchema { base: 28884, count: 1, props_offset: 1931, props_len: 0 }, BlockSchema { base: 28885, count: 1, props_offset: 1931, props_len: 0 },
    BlockSchema { base: 28886, count: 5, props_offset: 1931, props_len: 1 }, BlockSchema { base: 28891, count: 6, props_offset: 1932, props_len: 2 }, BlockSchema { base: 28897, count: 80, props_offset: 1934, props_len: 4 }, BlockSchema { base: 28977, count: 324, props_offset: 1938, props_len: 6 },
    BlockSchema { base: 29301, count: 1, props_offset: 1944, props_len: 0 }, BlockSchema { base: 29302, count: 6, props_offset: 1944, props_len: 2 }, BlockSchema { base: 29308, count: 80, props_offset: 1946, props_len: 4 }, BlockSchema { base: 29388, count: 324, props_offset: 1950, props_len: 6 },
    BlockSchema { base: 29712, count: 1, props_offset: 1956, props_len: 0 }, BlockSchema { base: 29713, count: 6, props_offset: 1956, props_len: 2 }, BlockSchema { base: 29719, count: 80, props_offset: 1958, props_len: 4 }, BlockSchema { base: 29799, count: 324, props_offset: 1962, props_len: 6 },
    BlockSchema { base: 30123, count: 1, props_offset: 1968, props_len: 0 }, BlockSchema { base: 30124, count: 1, props_offset: 1968, props_len: 0 }, BlockSchema { base: 30125, count: 6, props_offset: 1968, props_len: 2 }, BlockSchema { base: 30131, count: 80, props_offset: 1970, props_len: 4 },
    BlockSchema { base: 30211, count: 324, props_offset: 1974, props_len: 6 }, BlockSchema { base: 30535, count: 1, props_offset: 1980, props_len: 0 }, BlockSchema { base: 30536, count: 6, props_offset: 1980, props_len: 2 }, BlockSchema { base: 30542, count: 80, props_offset: 1982, props_len: 4 },
    BlockSchema { base: 30622, count: 324, props_offset: 1986, props_len: 6 }, BlockSchema { base: 30946, count: 1, props_offset: 1992, props_len: 0 }, BlockSchema { base: 30947, count: 6, props_offset: 1992, props_len: 2 }, BlockSchema { base: 30953, count: 80, props_offset: 1994, props_len: 4 },
    BlockSchema { base: 31033, count: 324, props_offset: 1998, props_len: 6 }, BlockSchema { base: 31357, count: 1, props_offset: 2004, props_len: 0 }, BlockSchema { base: 31358, count: 1, props_offset: 2004, props_len: 0 }, BlockSchema { base: 31359, count: 3, props_offset: 2004, props_len: 1 },
    BlockSchema { base: 31362, count: 6, props_offset: 2005, props_len: 2 }, BlockSchema { base: 31368, count: 80, props_offset: 2007, props_len: 4 }, BlockSchema { base: 31448, count: 324, props_offset: 2011, props_len: 6 }, BlockSchema { base: 31772, count: 1, props_offset: 2017, props_len: 0 },
    BlockSchema { base: 31773, count: 6, props_offset: 2017, props_len: 2 }, BlockSchema { base: 31779, count: 80, props_offset: 2019, props_len: 4 }, BlockSchema { base: 31859, count: 324, props_offset: 2023, props_len: 6 }, BlockSchema { base: 32183, count: 1, props_offset: 2029, props_len: 0 },
    BlockSchema { base: 32184, count: 6, props_offset: 2029, props_len: 2 }, BlockSchema { base: 32190, count: 80, props_offset: 2031, props_len: 4 }, BlockSchema { base: 32270, count: 324, props_offset: 2035, props_len: 6 }, BlockSchema { base: 32594, count: 1, props_offset: 2041, props_len: 0 },
    BlockSchema { base: 32595, count: 1, props_offset: 2041, props_len: 0 }, BlockSchema { base: 32596, count: 96, props_offset: 2041, props_len: 3 }, BlockSchema { base: 32692, count: 384, props_offset: 2044, props_len: 4 }, BlockSchema { base: 33076, count: 1, props_offset: 2048, props_len: 0 },
    BlockSchema { base: 33077, count: 128, props_offset: 2048, props_len: 7 }, BlockSchema { base: 33205, count: 2, props_offset: 2055, props_len: 1 }, BlockSchema { base: 33207, count: 8, props_offset: 2056, props_len: 3 }, BlockSchema { base: 33215, count: 1, props_offset: 2059, props_len: 0 },
    BlockSchema { base: 33216, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33217, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33218, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33219, count: 1, props_offset: 2059, props_len: 0 },
    BlockSchema { base: 33220, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33221, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33222, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33223, count: 1, props_offset: 2059, props_len: 0 },
    BlockSchema { base: 33224, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33225, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33226, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33227, count: 1, props_offset: 2059, props_len: 0 },
    BlockSchema { base: 33228, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33229, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33230, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33231, count: 1, props_offset: 2059, props_len: 0 },
    BlockSchema { base: 33232, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33233, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33234, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33235, count: 1, props_offset: 2059, props_len: 0 },
    BlockSchema { base: 33236, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33237, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33238, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33239, count: 1, props_offset: 2059, props_len: 0 },
    BlockSchema { base: 33240, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33241, count: 1, props_offset: 2059, props_len: 0 }, BlockSchema { base: 33242, count: 80, props_offset: 2059, props_len: 4 }, BlockSchema { base: 33322, count: 80, props_offset: 2063, props_len: 4 },
    BlockSchema { base: 33402, count: 80, props_offset: 2067, props_len: 4 }, BlockSchema { base: 33482, count: 80, props_offset: 2071, props_len: 4 }, BlockSchema { base: 33562, count: 80, props_offset: 2075, props_len: 4 }, BlockSchema { base: 33642, count: 80, props_offset: 2079, props_len: 4 },
    BlockSchema { base: 33722, count: 80, props_offset: 2083, props_len: 4 }, BlockSchema { base: 33802, count: 80, props_offset: 2087, props_len: 4 }, BlockSchema { base: 33882, count: 6, props_offset: 2091, props_len: 2 }, BlockSchema { base: 33888, count: 6, props_offset: 2093, props_len: 2 },
    BlockSchema { base: 33894, count: 6, props_offset: 2095, props_len: 2 }, BlockSchema { base: 33900, count: 6, props_offset: 2097, props_len: 2 }, BlockSchema { base: 33906, count: 6, props_offset: 2099, props_len: 2 }, BlockSchema { base: 33912, count: 6, props_offset: 2101, props_len: 2 },
    BlockSchema { base: 33918, count: 6, props_offset: 2103, props_len: 2 }, BlockSchema { base: 33924, count: 6, props_offset: 2105, props_len: 2 }, BlockSchema { base: 33930, count: 64, props_offset: 2107, props_len: 5 }, BlockSchema { base: 33994, count: 64, props_offset: 2112, props_len: 5 },
    BlockSchema { base: 34058, count: 64, props_offset: 2117, props_len: 5 }, BlockSchema { base: 34122, count: 64, props_offset: 2122, props_len: 5 }, BlockSchema { base: 34186, count: 64, props_offset: 2127, props_len: 5 }, BlockSchema { base: 34250, count: 64, props_offset: 2132, props_len: 5 },
    BlockSchema { base: 34314, count: 64, props_offset: 2137, props_len: 5 }, BlockSchema { base: 34378, count: 64, props_offset: 2142, props_len: 5 }, BlockSchema { base: 34442, count: 64, props_offset: 2147, props_len: 5 }, BlockSchema { base: 34506, count: 64, props_offset: 2152, props_len: 5 },
    BlockSchema { base: 34570, count: 64, props_offset: 2157, props_len: 5 }, BlockSchema { base: 34634, count: 64, props_offset: 2162, props_len: 5 }, BlockSchema { base: 34698, count: 64, props_offset: 2167, props_len: 5 }, BlockSchema { base: 34762, count: 64, props_offset: 2172, props_len: 5 },
    BlockSchema { base: 34826, count: 64, props_offset: 2177, props_len: 5 }, BlockSchema { base: 34890, count: 64, props_offset: 2182, props_len: 5 }, BlockSchema { base: 34954, count: 2, props_offset: 2187, props_len: 1 }, BlockSchema { base: 34956, count: 2, props_offset: 2188, props_len: 1 },
    BlockSchema { base: 34958, count: 2, props_offset: 2189, props_len: 1 }, BlockSchema { base: 34960, count: 2, props_offset: 2190, props_len: 1 }, BlockSchema { base: 34962, count: 2, props_offset: 2191, props_len: 1 }, BlockSchema { base: 34964, count: 2, props_offset: 2192, props_len: 1 },
    BlockSchema { base: 34966, count: 2, props_offset: 2193, props_len: 1 }, BlockSchema { base: 34968, count: 2, props_offset: 2194, props_len: 1 }, BlockSchema { base: 34970, count: 4, props_offset: 2195, props_len: 2 }, BlockSchema { base: 34974, count: 4, props_offset: 2197, props_len: 2 },
    BlockSchema { base: 34978, count: 4, props_offset: 2199, props_len: 2 }, BlockSchema { base: 34982, count: 4, props_offset: 2201, props_len: 2 }, BlockSchema { base: 34986, count: 4, props_offset: 2203, props_len: 2 }, BlockSchema { base: 34990, count: 4, props_offset: 2205, props_len: 2 },
    BlockSchema { base: 34994, count: 4, props_offset: 2207, props_len: 2 }, BlockSchema { base: 34998, count: 4, props_offset: 2209, props_len: 2 }, BlockSchema { base: 35002, count: 24, props_offset: 2211, props_len: 3 }, BlockSchema { base: 35026, count: 24, props_offset: 2214, props_len: 3 },
    BlockSchema { base: 35050, count: 24, props_offset: 2217, props_len: 3 }, BlockSchema { base: 35074, count: 24, props_offset: 2220, props_len: 3 }, BlockSchema { base: 35098, count: 24, props_offset: 2223, props_len: 3 }, BlockSchema { base: 35122, count: 24, props_offset: 2226, props_len: 3 },
    BlockSchema { base: 35146, count: 24, props_offset: 2229, props_len: 3 }, BlockSchema { base: 35170, count: 24, props_offset: 2232, props_len: 3 }, BlockSchema { base: 35194, count: 32, props_offset: 2235, props_len: 3 }, BlockSchema { base: 35226, count: 32, props_offset: 2238, props_len: 3 },
    BlockSchema { base: 35258, count: 32, props_offset: 2241, props_len: 3 }, BlockSchema { base: 35290, count: 32, props_offset: 2244, props_len: 3 }, BlockSchema { base: 35322, count: 32, props_offset: 2247, props_len: 3 }, BlockSchema { base: 35354, count: 32, props_offset: 2250, props_len: 3 },
    BlockSchema { base: 35386, count: 32, props_offset: 2253, props_len: 3 }, BlockSchema { base: 35418, count: 32, props_offset: 2256, props_len: 3 }, BlockSchema { base: 35450, count: 24, props_offset: 2259, props_len: 3 }, BlockSchema { base: 35474, count: 24, props_offset: 2262, props_len: 3 },
    BlockSchema { base: 35498, count: 24, props_offset: 2265, props_len: 3 }, BlockSchema { base: 35522, count: 24, props_offset: 2268, props_len: 3 }, BlockSchema { base: 35546, count: 24, props_offset: 2271, props_len: 3 }, BlockSchema { base: 35570, count: 24, props_offset: 2274, props_len: 3 },
    BlockSchema { base: 35594, count: 24, props_offset: 2277, props_len: 3 }, BlockSchema { base: 35618, count: 24, props_offset: 2280, props_len: 3 }, BlockSchema { base: 35642, count: 1, props_offset: 2283, props_len: 0 }, BlockSchema { base: 35643, count: 40, props_offset: 2283, props_len: 4 },
    BlockSchema { base: 35683, count: 20, props_offset: 2287, props_len: 3 }, BlockSchema { base: 35703, count: 20, props_offset: 2290, props_len: 3 }, BlockSchema { base: 35723, count: 52, props_offset: 2293, props_len: 2 }, BlockSchema { base: 35775, count: 2, props_offset: 2295, props_len: 1 },
    BlockSchema { base: 35777, count: 1, props_offset: 2296, props_len: 0 }, BlockSchema { base: 35778, count: 1, props_offset: 2296, props_len: 0 }, BlockSchema { base: 35779, count: 1, props_offset: 2296, props_len: 0 }, BlockSchema { base: 35780, count: 1, props_offset: 2296, props_len: 0 },
    BlockSchema { base: 35781, count: 16, props_offset: 2296, props_len: 2 }, BlockSchema { base: 35797, count: 16, props_offset: 2298, props_len: 2 }, BlockSchema { base: 35813, count: 16, props_offset: 2300, props_len: 2 }, BlockSchema { base: 35829, count: 1, props_offset: 2302, props_len: 0 },
    BlockSchema { base: 35830, count: 32, props_offset: 2302, props_len: 3 }, BlockSchema { base: 35862, count: 8, props_offset: 2305, props_len: 2 }, BlockSchema { base: 35870, count: 16, props_offset: 2307, props_len: 3 }, BlockSchema { base: 35886, count: 2, props_offset: 2310, props_len: 1 },
    BlockSchema { base: 35888, count: 1, props_offset: 2311, props_len: 0 }, BlockSchema { base: 35889, count: 1, props_offset: 2311, props_len: 0 }, BlockSchema { base: 35890, count: 3, props_offset: 2311, props_len: 1 }, BlockSchema { base: 35893, count: 1, props_offset: 2312, props_len: 0 },
    BlockSchema { base: 35894, count: 80, props_offset: 2312, props_len: 4 }, BlockSchema { base: 35974, count: 6, props_offset: 2316, props_len: 2 }, BlockSchema { base: 35980, count: 324, props_offset: 2318, props_len: 6 }, BlockSchema { base: 36304, count: 1, props_offset: 2324, props_len: 0 },
    BlockSchema { base: 36305, count: 80, props_offset: 2324, props_len: 4 }, BlockSchema { base: 36385, count: 6, props_offset: 2328, props_len: 2 }, BlockSchema { base: 36391, count: 324, props_offset: 2330, props_len: 6 }, BlockSchema { base: 36715, count: 1, props_offset: 2336, props_len: 0 },
    BlockSchema { base: 36716, count: 80, props_offset: 2336, props_len: 4 }, BlockSchema { base: 36796, count: 6, props_offset: 2340, props_len: 2 }, BlockSchema { base: 36802, count: 324, props_offset: 2342, props_len: 6 }, BlockSchema { base: 37126, count: 1, props_offset: 2348, props_len: 0 },
    BlockSchema { base: 37127, count: 80, props_offset: 2348, props_len: 4 }, BlockSchema { base: 37207, count: 6, props_offset: 2352, props_len: 2 }, BlockSchema { base: 37213, count: 324, props_offset: 2354, props_len: 6 }, BlockSchema { base: 37537, count: 1, props_offset: 2360, props_len: 0 },
    BlockSchema { base: 37538, count: 1, props_offset: 2360, props_len: 0 }, BlockSchema { base: 37539, count: 1, props_offset: 2360, props_len: 0 }, BlockSchema { base: 37540, count: 3, props_offset: 2360, props_len: 1 }, BlockSchema { base: 37543, count: 1, props_offset: 2361, props_len: 0 },
    BlockSchema { base: 37544, count: 1, props_offset: 2361, props_len: 0 }, BlockSchema { base: 37545, count: 1, props_offset: 2361, props_len: 0 }, BlockSchema { base: 37546, count: 1, props_offset: 2361, props_len: 0 }, BlockSchema { base: 37547, count: 1, props_offset: 2361, props_len: 0 },
    BlockSchema { base: 37548, count: 1, props_offset: 2361, props_len: 0 }, BlockSchema { base: 37549, count: 3, props_offset: 2361, props_len: 1 }, BlockSchema { base: 37552, count: 3, props_offset: 2362, props_len: 1 }, BlockSchema { base: 37555, count: 3, props_offset: 2363, props_len: 1 },
    BlockSchema { base: 37558, count: 1, props_offset: 2364, props_len: 0 }, BlockSchema { base: 37559, count: 1, props_offset: 2364, props_len: 0 }, BlockSchema { base: 37560, count: 16, props_offset: 2364, props_len: 3 }, BlockSchema { base: 37576, count: 48, props_offset: 2367, props_len: 3 },
    BlockSchema { base: 37624, count: 12, props_offset: 2370, props_len: 2 }, BlockSchema { base: 37636, count: 32, props_offset: 2372, props_len: 3 }, BlockSchema { base: 37668, count: 2, props_offset: 2375, props_len: 1 }, BlockSchema { base: 37670, count: 1, props_offset: 2376, props_len: 0 },
    BlockSchema { base: 37671, count: 162, props_offset: 2376, props_len: 5 }, BlockSchema { base: 37833, count: 2, props_offset: 2381, props_len: 1 }, BlockSchema { base: 37835, count: 1, props_offset: 2382, props_len: 0 }, BlockSchema { base: 37836, count: 1, props_offset: 2382, props_len: 0 },
    BlockSchema { base: 37837, count: 1, props_offset: 2382, props_len: 0 }, BlockSchema { base: 37838, count: 1, props_offset: 2382, props_len: 0 }, BlockSchema { base: 37839, count: 1, props_offset: 2382, props_len: 0 },
];
pub const PROP_SCHEMAS: [PropSchema; 2382] = [
    PropSchema { prop: 79, stride: 1, values_offset: 0, values_len: 2 }, PropSchema { prop: 79, stride: 1, values_offset: 2, values_len: 2 }, PropSchema { prop: 3, stride: 1, values_offset: 4, values_len: 3 }, PropSchema { prop: 81, stride: 1, values_offset: 7, values_len: 2 },
    PropSchema { prop: 81, stride: 1, values_offset: 9, values_len: 2 }, PropSchema { prop: 81, stride: 1, values_offset: 11, values_len: 2 }, PropSchema { prop: 81, stride: 1, values_offset: 13, values_len: 2 }, PropSchema { prop: 81, stride: 1, values_offset: 15, values_len: 2 },
    PropSchema { prop: 81, stride: 1, values_offset: 17, values_len: 2 }, PropSchema { prop: 81, stride: 1, values_offset: 19, values_len: 2 }, PropSchema { prop: 81, stride: 1, values_offset: 21, values_len: 2 }, PropSchema { prop: 0, stride: 8, values_offset: 23, values_len: 5 },
    PropSchema { prop: 31, stride: 4, values_offset: 28, values_len: 2 }, PropSchema { prop: 81, stride: 2, values_offset: 30, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 32, values_len: 2 }, PropSchema { prop: 81, stride: 1, values_offset: 34, values_len: 2 },
    PropSchema { prop: 46, stride: 1, values_offset: 36, values_len: 16 }, PropSchema { prop: 46, stride: 1, values_offset: 52, values_len: 16 }, PropSchema { prop: 21, stride: 1, values_offset: 68, values_len: 4 }, PropSchema { prop: 21, stride: 1, values_offset: 72, values_len: 4 },
    PropSchema { prop: 3, stride: 1, values_offset: 76, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 79, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 82, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 85, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 88, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 91, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 94, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 97, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 100, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 103, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 106, values_len: 2 }, PropSchema { prop: 3, stride: 1, values_offset: 108, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 111, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 114, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 117, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 120, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 123, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 126, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 129, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 132, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 135, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 138, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 141, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 144, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 147, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 150, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 153, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 156, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 159, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 162, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 165, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 168, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 171, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 174, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 177, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 180, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 183, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 186, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 189, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 192, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 195, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 198, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 201, values_len: 3 }, PropSchema { prop: 18, stride: 4, values_offset: 204, values_len: 7 },
    PropSchema { prop: 59, stride: 2, values_offset: 211, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 213, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 215, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 222, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 224, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 226, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 233, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 235, values_len: 2 },
    PropSchema { prop: 18, stride: 4, values_offset: 237, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 244, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 246, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 248, values_len: 7 },
    PropSchema { prop: 59, stride: 2, values_offset: 255, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 257, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 259, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 266, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 268, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 270, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 277, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 279, values_len: 2 },
    PropSchema { prop: 18, stride: 4, values_offset: 281, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 288, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 290, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 292, values_len: 7 },
    PropSchema { prop: 59, stride: 2, values_offset: 299, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 301, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 303, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 310, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 312, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 314, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 321, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 323, values_len: 2 },
    PropSchema { prop: 18, stride: 4, values_offset: 325, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 332, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 334, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 336, values_len: 7 },
    PropSchema { prop: 59, stride: 2, values_offset: 343, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 345, values_len: 2 }, PropSchema { prop: 18, stride: 4, values_offset: 347, values_len: 7 }, PropSchema { prop: 59, stride: 2, values_offset: 354, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 356, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 358, values_len: 6 }, PropSchema { prop: 86, stride: 1, values_offset: 364, values_len: 2 }, PropSchema { prop: 42, stride: 50, values_offset: 366, values_len: 27 },
    PropSchema { prop: 53, stride: 2, values_offset: 393, values_len: 25 }, PropSchema { prop: 64, stride: 1, values_offset: 418, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 420, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 424, values_len: 2 },
    PropSchema { prop: 58, stride: 1, values_offset: 426, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 428, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 432, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 434, values_len: 2 },
    PropSchema { prop: 28, stride: 4, values_offset: 436, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 440, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 442, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 444, values_len: 4 },
    PropSchema { prop: 54, stride: 2, values_offset: 448, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 450, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 452, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 456, values_len: 2 },
    PropSchema { prop: 58, stride: 1, values_offset: 458, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 460, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 464, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 466, values_len: 2 },
    PropSchema { prop: 28, stride: 4, values_offset: 468, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 472, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 474, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 476, values_len: 4 },
    PropSchema { prop: 54, stride: 2, values_offset: 480, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 482, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 484, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 488, values_len: 2 },
    PropSchema { prop: 58, stride: 1, values_offset: 490, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 492, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 496, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 498, values_len: 2 },
    PropSchema { prop: 28, stride: 4, values_offset: 500, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 504, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 506, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 508, values_len: 4 },
    PropSchema { prop: 54, stride: 2, values_offset: 512, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 514, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 516, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 520, values_len: 2 },
    PropSchema { prop: 58, stride: 1, values_offset: 522, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 524, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 528, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 530, values_len: 2 },
    PropSchema { prop: 28, stride: 4, values_offset: 532, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 536, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 538, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 540, values_len: 4 },
    PropSchema { prop: 54, stride: 2, values_offset: 544, values_len: 2 }, PropSchema { prop: 58, stride: 1, values_offset: 546, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 548, values_len: 4 }, PropSchema { prop: 54, stride: 2, values_offset: 552, values_len: 2 },
    PropSchema { prop: 58, stride: 1, values_offset: 554, values_len: 2 }, PropSchema { prop: 64, stride: 12, values_offset: 556, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 558, values_len: 6 }, PropSchema { prop: 92, stride: 1, values_offset: 564, values_len: 2 },
    PropSchema { prop: 64, stride: 12, values_offset: 566, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 568, values_len: 6 }, PropSchema { prop: 92, stride: 1, values_offset: 574, values_len: 2 }, PropSchema { prop: 25, stride: 6, values_offset: 576, values_len: 2 },
    PropSchema { prop: 28, stride: 1, values_offset: 578, values_len: 6 }, PropSchema { prop: 30, stride: 1, values_offset: 584, values_len: 2 }, PropSchema { prop: 25, stride: 6, values_offset: 586, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 588, values_len: 6 },
    PropSchema { prop: 28, stride: 4, values_offset: 594, values_len: 6 }, PropSchema { prop: 69, stride: 2, values_offset: 600, values_len: 2 }, PropSchema { prop: 87, stride: 1, values_offset: 602, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 604, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 608, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 610, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 615, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 617, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 621, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 623, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 628, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 630, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 634, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 636, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 641, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 643, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 647, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 649, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 654, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 656, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 660, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 662, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 667, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 669, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 673, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 675, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 680, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 682, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 686, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 688, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 693, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 695, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 699, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 701, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 706, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 708, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 712, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 714, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 719, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 721, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 725, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 727, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 732, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 734, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 738, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 740, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 745, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 747, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 751, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 753, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 758, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 760, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 764, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 766, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 771, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 773, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 777, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 779, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 784, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 786, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 790, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 792, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 797, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 799, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 803, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 805, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 810, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 812, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 815, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 817, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 820, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 822, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 825, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 827, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 830, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 832, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 835, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 837, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 840, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 842, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 845, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 847, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 850, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 852, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 855, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 857, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 860, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 862, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 865, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 867, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 870, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 872, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 875, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 877, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 880, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 882, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 885, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 887, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 890, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 892, values_len: 6 },
    PropSchema { prop: 87, stride: 1, values_offset: 898, values_len: 2 }, PropSchema { prop: 88, stride: 1, values_offset: 900, values_len: 2 }, PropSchema { prop: 28, stride: 64, values_offset: 902, values_len: 4 }, PropSchema { prop: 73, stride: 32, values_offset: 906, values_len: 2 },
    PropSchema { prop: 74, stride: 16, values_offset: 908, values_len: 2 }, PropSchema { prop: 75, stride: 8, values_offset: 910, values_len: 2 }, PropSchema { prop: 76, stride: 4, values_offset: 912, values_len: 2 }, PropSchema { prop: 77, stride: 2, values_offset: 914, values_len: 2 },
    PropSchema { prop: 78, stride: 1, values_offset: 916, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 918, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 922, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 924, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 928, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 930, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 934, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 936, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 940, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 942, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 946, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 948, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 952, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 954, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 958, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 960, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 964, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 966, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 970, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 972, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 976, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 978, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 982, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 984, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 988, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 990, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 994, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 996, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1000, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 1002, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 1006, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 1008, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1012, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 1014, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 1018, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 1020, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1024, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 1026, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 1030, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 1032, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1036, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 1038, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 1042, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 1044, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1048, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 1050, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 1054, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 1056, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1060, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 1062, values_len: 4 }, PropSchema { prop: 64, stride: 8, values_offset: 1066, values_len: 2 }, PropSchema { prop: 71, stride: 2, values_offset: 1068, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1072, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 1074, values_len: 4 }, PropSchema { prop: 0, stride: 32, values_offset: 1078, values_len: 16 }, PropSchema { prop: 22, stride: 16, values_offset: 1094, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 1096, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 1098, values_len: 2 }, PropSchema { prop: 89, stride: 2, values_offset: 1100, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 1102, values_len: 2 },
    PropSchema { prop: 3, stride: 6, values_offset: 1104, values_len: 3 }, PropSchema { prop: 15, stride: 2, values_offset: 1107, values_len: 3 }, PropSchema { prop: 51, stride: 1, values_offset: 1110, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 1112, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 1116, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 1118, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 1123, values_len: 2 }, PropSchema { prop: 28, stride: 6, values_offset: 1125, values_len: 4 },
    PropSchema { prop: 87, stride: 2, values_offset: 1129, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 1132, values_len: 2 }, PropSchema { prop: 22, stride: 432, values_offset: 1134, values_len: 3 }, PropSchema { prop: 52, stride: 144, values_offset: 1137, values_len: 3 },
    PropSchema { prop: 63, stride: 9, values_offset: 1140, values_len: 16 }, PropSchema { prop: 80, stride: 3, values_offset: 1156, values_len: 3 }, PropSchema { prop: 93, stride: 1, values_offset: 1159, values_len: 3 }, PropSchema { prop: 0, stride: 1, values_offset: 1162, values_len: 8 },
    PropSchema { prop: 50, stride: 1, values_offset: 1170, values_len: 8 }, PropSchema { prop: 28, stride: 2, values_offset: 1178, values_len: 4 }, PropSchema { prop: 47, stride: 1, values_offset: 1182, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1184, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 1200, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1202, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1218, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1220, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 1236, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1238, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1254, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1256, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 1272, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1274, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1290, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1292, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 1308, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1310, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1326, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1328, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 1344, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1346, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1362, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1364, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 1380, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 1382, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 1386, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 1388, values_len: 2 },
    PropSchema { prop: 56, stride: 2, values_offset: 1390, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1392, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1394, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1398, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 1400, values_len: 10 }, PropSchema { prop: 92, stride: 1, values_offset: 1410, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 1412, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 1416, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 1418, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 1423, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1425, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1429, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 1431, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1435, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1437, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1441, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 1443, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1447, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1449, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1453, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 1455, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1459, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1461, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1465, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 1467, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1471, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1473, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1477, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 1479, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1483, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1485, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1489, values_len: 2 },
    PropSchema { prop: 1, stride: 32, values_offset: 1491, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1493, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1509, values_len: 2 }, PropSchema { prop: 1, stride: 32, values_offset: 1511, values_len: 2 },
    PropSchema { prop: 65, stride: 2, values_offset: 1513, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1529, values_len: 2 }, PropSchema { prop: 1, stride: 32, values_offset: 1531, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1533, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 1549, values_len: 2 }, PropSchema { prop: 1, stride: 32, values_offset: 1551, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1553, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1569, values_len: 2 },
    PropSchema { prop: 1, stride: 32, values_offset: 1571, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1573, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1589, values_len: 2 }, PropSchema { prop: 1, stride: 32, values_offset: 1591, values_len: 2 },
    PropSchema { prop: 65, stride: 2, values_offset: 1593, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1609, values_len: 2 }, PropSchema { prop: 1, stride: 32, values_offset: 1611, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1613, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 1629, values_len: 2 }, PropSchema { prop: 1, stride: 32, values_offset: 1631, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1633, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1649, values_len: 2 },
    PropSchema { prop: 1, stride: 32, values_offset: 1651, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1653, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1669, values_len: 2 }, PropSchema { prop: 1, stride: 32, values_offset: 1671, values_len: 2 },
    PropSchema { prop: 65, stride: 2, values_offset: 1673, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1689, values_len: 2 }, PropSchema { prop: 1, stride: 32, values_offset: 1691, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1693, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 1709, values_len: 2 }, PropSchema { prop: 1, stride: 32, values_offset: 1711, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1713, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1729, values_len: 2 },
    PropSchema { prop: 1, stride: 32, values_offset: 1731, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 1733, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 1749, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1751, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1755, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1757, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1761, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1763, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1767, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1769, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1773, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1775, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1779, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1781, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1785, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1787, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1791, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1793, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1797, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1799, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1803, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1805, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1809, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1811, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1815, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1817, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 1821, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 1823, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 1827, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 1829, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 1832, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 1836, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 1838, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 1840, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 1844, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 1846, values_len: 2 },
    PropSchema { prop: 56, stride: 2, values_offset: 1848, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1850, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1852, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1854, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 1856, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1858, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1860, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1862, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 1864, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1866, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1868, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 1870, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 1872, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 1874, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 1876, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 1878, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 1880, values_len: 4 }, PropSchema { prop: 47, stride: 1, values_offset: 1884, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 1886, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 1889, values_len: 4 },
    PropSchema { prop: 64, stride: 1, values_offset: 1893, values_len: 2 }, PropSchema { prop: 44, stride: 1, values_offset: 1895, values_len: 8 }, PropSchema { prop: 87, stride: 2, values_offset: 1903, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 1906, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 1908, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 1912, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 1914, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 1919, values_len: 2 },
    PropSchema { prop: 22, stride: 108, values_offset: 1921, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 1924, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 1927, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 1930, values_len: 2 },
    PropSchema { prop: 92, stride: 3, values_offset: 1932, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 1934, values_len: 3 }, PropSchema { prop: 0, stride: 1, values_offset: 1937, values_len: 16 }, PropSchema { prop: 0, stride: 1, values_offset: 1953, values_len: 16 },
    PropSchema { prop: 36, stride: 2, values_offset: 1969, values_len: 2 }, PropSchema { prop: 61, stride: 1, values_offset: 1971, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 1973, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 1975, values_len: 2 },
    PropSchema { prop: 80, stride: 4, values_offset: 1977, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 1979, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 1981, values_len: 2 }, PropSchema { prop: 3, stride: 1, values_offset: 1983, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 1986, values_len: 3 }, PropSchema { prop: 28, stride: 1, values_offset: 1989, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 1993, values_len: 4 }, PropSchema { prop: 3, stride: 1, values_offset: 1997, values_len: 2 },
    PropSchema { prop: 28, stride: 1, values_offset: 1999, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 2003, values_len: 4 }, PropSchema { prop: 5, stride: 1, values_offset: 2007, values_len: 7 }, PropSchema { prop: 16, stride: 16, values_offset: 2014, values_len: 4 },
    PropSchema { prop: 28, stride: 4, values_offset: 2018, values_len: 4 }, PropSchema { prop: 48, stride: 2, values_offset: 2022, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 2024, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 2026, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 2030, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 2032, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 2034, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 2036, values_len: 2 },
    PropSchema { prop: 28, stride: 16, values_offset: 2038, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 2042, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 2044, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 2046, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 2048, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 2050, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 2054, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 2056, values_len: 2 },
    PropSchema { prop: 64, stride: 2, values_offset: 2058, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 2060, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 2062, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 2066, values_len: 2 },
    PropSchema { prop: 56, stride: 4, values_offset: 2068, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 2070, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 2072, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 2074, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 2078, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 2080, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 2082, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 2084, values_len: 2 },
    PropSchema { prop: 28, stride: 16, values_offset: 2086, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 2090, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 2092, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 2094, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 2096, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 2098, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 2102, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 2104, values_len: 2 },
    PropSchema { prop: 64, stride: 2, values_offset: 2106, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 2108, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 2110, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 2114, values_len: 2 },
    PropSchema { prop: 56, stride: 4, values_offset: 2116, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 2118, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 2120, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 2122, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 2126, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 2128, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 2130, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 2132, values_len: 2 },
    PropSchema { prop: 28, stride: 16, values_offset: 2134, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 2138, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 2140, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 2142, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 2144, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 2146, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 2150, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 2152, values_len: 2 },
    PropSchema { prop: 64, stride: 2, values_offset: 2154, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 2156, values_len: 2 }, PropSchema { prop: 19, stride: 32, values_offset: 2158, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2160, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 2162, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2164, values_len: 2 }, PropSchema { prop: 89, stride: 2, values_offset: 2166, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2168, values_len: 2 },
    PropSchema { prop: 19, stride: 32, values_offset: 2170, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2172, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2174, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2176, values_len: 2 },
    PropSchema { prop: 89, stride: 2, values_offset: 2178, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2180, values_len: 2 }, PropSchema { prop: 19, stride: 32, values_offset: 2182, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2184, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 2186, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2188, values_len: 2 }, PropSchema { prop: 89, stride: 2, values_offset: 2190, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2192, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 2194, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2196, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2198, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2200, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 2202, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2204, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2206, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2208, values_len: 2 },
    PropSchema { prop: 92, stride: 2, values_offset: 2210, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2212, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2214, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2216, values_len: 2 },
    PropSchema { prop: 80, stride: 4, values_offset: 2218, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2220, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2222, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2224, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 2226, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2228, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2230, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2232, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 2234, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2236, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2238, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2240, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 2242, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2244, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2246, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2248, values_len: 2 },
    PropSchema { prop: 92, stride: 2, values_offset: 2250, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2252, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2254, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2256, values_len: 2 },
    PropSchema { prop: 80, stride: 4, values_offset: 2258, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2260, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2262, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2264, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 2266, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2268, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2270, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2272, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 2274, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2276, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2278, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2280, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 2282, values_len: 2 }, PropSchema { prop: 3, stride: 2, values_offset: 2284, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 2287, values_len: 2 }, PropSchema { prop: 3, stride: 2, values_offset: 2289, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 2292, values_len: 2 }, PropSchema { prop: 3, stride: 2, values_offset: 2294, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 2297, values_len: 2 }, PropSchema { prop: 3, stride: 2, values_offset: 2299, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 2302, values_len: 2 }, PropSchema { prop: 3, stride: 2, values_offset: 2304, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 2307, values_len: 2 }, PropSchema { prop: 3, stride: 2, values_offset: 2309, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 2312, values_len: 2 }, PropSchema { prop: 3, stride: 2, values_offset: 2314, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 2317, values_len: 2 }, PropSchema { prop: 3, stride: 2, values_offset: 2319, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 2322, values_len: 2 }, PropSchema { prop: 3, stride: 2, values_offset: 2324, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 2327, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2329, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 2331, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2333, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2335, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2337, values_len: 2 },
    PropSchema { prop: 28, stride: 1, values_offset: 2339, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 2343, values_len: 4 }, PropSchema { prop: 0, stride: 1, values_offset: 2347, values_len: 8 }, PropSchema { prop: 0, stride: 1, values_offset: 2355, values_len: 8 },
    PropSchema { prop: 22, stride: 16, values_offset: 2363, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2365, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2367, values_len: 2 }, PropSchema { prop: 89, stride: 2, values_offset: 2369, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 2371, values_len: 2 }, PropSchema { prop: 19, stride: 64, values_offset: 2373, values_len: 2 }, PropSchema { prop: 22, stride: 32, values_offset: 2375, values_len: 2 }, PropSchema { prop: 52, stride: 16, values_offset: 2377, values_len: 2 },
    PropSchema { prop: 80, stride: 8, values_offset: 2379, values_len: 2 }, PropSchema { prop: 89, stride: 4, values_offset: 2381, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2383, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2385, values_len: 2 },
    PropSchema { prop: 19, stride: 64, values_offset: 2387, values_len: 2 }, PropSchema { prop: 22, stride: 32, values_offset: 2389, values_len: 2 }, PropSchema { prop: 52, stride: 16, values_offset: 2391, values_len: 2 }, PropSchema { prop: 80, stride: 8, values_offset: 2393, values_len: 2 },
    PropSchema { prop: 89, stride: 4, values_offset: 2395, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2397, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2399, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 2401, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 2405, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 2407, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 2409, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 2411, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 2415, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 2417, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 2422, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 2424, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 2428, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 2430, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 2435, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 2437, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 2441, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 2443, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 2448, values_len: 2 }, PropSchema { prop: 79, stride: 1, values_offset: 2450, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 2452, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 2456, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 2458, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 2463, values_len: 2 },
    PropSchema { prop: 87, stride: 2, values_offset: 2465, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 2468, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 2470, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 2473, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 2476, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 2479, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 2481, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2483, values_len: 3 },
    PropSchema { prop: 22, stride: 16, values_offset: 2486, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2488, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 2490, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 2492, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 2494, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 2496, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 2500, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 2502, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 2507, values_len: 2 }, PropSchema { prop: 0, stride: 1, values_offset: 2509, values_len: 4 }, PropSchema { prop: 33, stride: 4, values_offset: 2513, values_len: 2 }, PropSchema { prop: 34, stride: 2, values_offset: 2515, values_len: 2 },
    PropSchema { prop: 35, stride: 1, values_offset: 2517, values_len: 2 }, PropSchema { prop: 46, stride: 1, values_offset: 2519, values_len: 3 }, PropSchema { prop: 46, stride: 1, values_offset: 2522, values_len: 3 }, PropSchema { prop: 26, stride: 4, values_offset: 2525, values_len: 2 },
    PropSchema { prop: 28, stride: 1, values_offset: 2527, values_len: 4 }, PropSchema { prop: 47, stride: 1, values_offset: 2531, values_len: 2 }, PropSchema { prop: 0, stride: 4, values_offset: 2533, values_len: 3 }, PropSchema { prop: 28, stride: 1, values_offset: 2536, values_len: 4 },
    PropSchema { prop: 0, stride: 4, values_offset: 2540, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 2542, values_len: 4 }, PropSchema { prop: 28, stride: 20, values_offset: 2546, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 2550, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 2552, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 2557, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 2559, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 2563, values_len: 2 },
    PropSchema { prop: 1, stride: 8, values_offset: 2565, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 2567, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2571, values_len: 2 }, PropSchema { prop: 1, stride: 64, values_offset: 2573, values_len: 2 },
    PropSchema { prop: 17, stride: 32, values_offset: 2575, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 2577, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 2579, values_len: 2 }, PropSchema { prop: 64, stride: 4, values_offset: 2581, values_len: 2 },
    PropSchema { prop: 80, stride: 2, values_offset: 2583, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2585, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 2587, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 2591, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 2593, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 2598, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 2600, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 2604, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 2606, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 2611, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 2613, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 2617, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 2619, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 2624, values_len: 2 }, PropSchema { prop: 11, stride: 6, values_offset: 2626, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 2628, values_len: 6 },
    PropSchema { prop: 22, stride: 108, values_offset: 2634, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 2637, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 2640, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 2643, values_len: 2 },
    PropSchema { prop: 92, stride: 3, values_offset: 2645, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2647, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 2650, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 2653, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 2656, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 2659, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 2661, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 2663, values_len: 3 },
    PropSchema { prop: 0, stride: 1, values_offset: 2666, values_len: 8 }, PropSchema { prop: 0, stride: 1, values_offset: 2674, values_len: 8 }, PropSchema { prop: 27, stride: 8, values_offset: 2682, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 2685, values_len: 4 },
    PropSchema { prop: 64, stride: 1, values_offset: 2689, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 2691, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 2694, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2698, values_len: 2 },
    PropSchema { prop: 27, stride: 8, values_offset: 2700, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 2703, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2707, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 2709, values_len: 3 },
    PropSchema { prop: 28, stride: 2, values_offset: 2712, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2716, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 2718, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 2721, values_len: 4 },
    PropSchema { prop: 64, stride: 1, values_offset: 2725, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 2727, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 2730, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2734, values_len: 2 },
    PropSchema { prop: 27, stride: 8, values_offset: 2736, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 2739, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2743, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 2745, values_len: 3 },
    PropSchema { prop: 28, stride: 2, values_offset: 2748, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2752, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 2754, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 2757, values_len: 4 },
    PropSchema { prop: 64, stride: 1, values_offset: 2761, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 2763, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 2766, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2770, values_len: 2 },
    PropSchema { prop: 27, stride: 8, values_offset: 2772, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 2775, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2779, values_len: 2 }, PropSchema { prop: 64, stride: 16, values_offset: 2781, values_len: 2 },
    PropSchema { prop: 65, stride: 1, values_offset: 2783, values_len: 16 }, PropSchema { prop: 28, stride: 2, values_offset: 2799, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2803, values_len: 2 }, PropSchema { prop: 64, stride: 16, values_offset: 2805, values_len: 2 },
    PropSchema { prop: 65, stride: 1, values_offset: 2807, values_len: 16 }, PropSchema { prop: 28, stride: 2, values_offset: 2823, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2827, values_len: 2 }, PropSchema { prop: 64, stride: 16, values_offset: 2829, values_len: 2 },
    PropSchema { prop: 65, stride: 1, values_offset: 2831, values_len: 16 }, PropSchema { prop: 28, stride: 2, values_offset: 2847, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2851, values_len: 2 }, PropSchema { prop: 64, stride: 16, values_offset: 2853, values_len: 2 },
    PropSchema { prop: 65, stride: 1, values_offset: 2855, values_len: 16 }, PropSchema { prop: 28, stride: 2, values_offset: 2871, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2875, values_len: 2 }, PropSchema { prop: 64, stride: 16, values_offset: 2877, values_len: 2 },
    PropSchema { prop: 65, stride: 1, values_offset: 2879, values_len: 16 }, PropSchema { prop: 28, stride: 2, values_offset: 2895, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2899, values_len: 2 }, PropSchema { prop: 64, stride: 16, values_offset: 2901, values_len: 2 },
    PropSchema { prop: 65, stride: 1, values_offset: 2903, values_len: 16 }, PropSchema { prop: 28, stride: 2, values_offset: 2919, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2923, values_len: 2 }, PropSchema { prop: 64, stride: 16, values_offset: 2925, values_len: 2 },
    PropSchema { prop: 65, stride: 1, values_offset: 2927, values_len: 16 }, PropSchema { prop: 28, stride: 2, values_offset: 2943, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 2947, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 2949, values_len: 4 },
    PropSchema { prop: 28, stride: 1, values_offset: 2953, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 2957, values_len: 4 }, PropSchema { prop: 28, stride: 6, values_offset: 2961, values_len: 4 }, PropSchema { prop: 87, stride: 2, values_offset: 2965, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 2968, values_len: 2 }, PropSchema { prop: 63, stride: 1, values_offset: 2970, values_len: 16 }, PropSchema { prop: 63, stride: 1, values_offset: 2986, values_len: 16 }, PropSchema { prop: 28, stride: 4, values_offset: 3002, values_len: 4 },
    PropSchema { prop: 49, stride: 2, values_offset: 3006, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 3008, values_len: 2 }, PropSchema { prop: 43, stride: 16, values_offset: 3010, values_len: 2 }, PropSchema { prop: 63, stride: 1, values_offset: 3012, values_len: 16 },
    PropSchema { prop: 24, stride: 5, values_offset: 3028, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 3030, values_len: 5 }, PropSchema { prop: 3, stride: 1, values_offset: 3035, values_len: 3 }, PropSchema { prop: 28, stride: 20, values_offset: 3038, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 3042, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3044, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3049, values_len: 2 }, PropSchema { prop: 64, stride: 12, values_offset: 3051, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 3053, values_len: 6 }, PropSchema { prop: 92, stride: 1, values_offset: 3059, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 3061, values_len: 6 }, PropSchema { prop: 86, stride: 1, values_offset: 3067, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 3069, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3071, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3073, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3075, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 3077, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3079, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3081, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3083, values_len: 2 },
    PropSchema { prop: 92, stride: 2, values_offset: 3085, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3087, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3089, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3091, values_len: 2 },
    PropSchema { prop: 80, stride: 4, values_offset: 3093, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3095, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3097, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3099, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 3101, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3103, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3105, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3107, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 3109, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3111, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3113, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3115, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 3117, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3119, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3121, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3123, values_len: 2 },
    PropSchema { prop: 92, stride: 2, values_offset: 3125, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3127, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3129, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3131, values_len: 2 },
    PropSchema { prop: 80, stride: 4, values_offset: 3133, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3135, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3137, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3139, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 3141, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3143, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3145, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3147, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 3149, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3151, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3153, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3155, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 3157, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3159, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3161, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3163, values_len: 2 },
    PropSchema { prop: 92, stride: 2, values_offset: 3165, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3167, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3169, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3171, values_len: 2 },
    PropSchema { prop: 80, stride: 4, values_offset: 3173, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3175, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3177, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3179, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 3181, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3183, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3185, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3187, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 3189, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3191, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3193, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3195, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 3197, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3199, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3201, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3203, values_len: 2 },
    PropSchema { prop: 92, stride: 2, values_offset: 3205, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3207, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3209, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 3211, values_len: 2 },
    PropSchema { prop: 80, stride: 4, values_offset: 3213, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3215, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3217, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 3219, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 3221, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 3223, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 3225, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3227, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3229, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3233, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3235, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3240, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3242, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3246, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3248, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3253, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3255, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3259, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3261, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3266, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3268, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3272, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3274, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3279, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3281, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3285, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3287, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3292, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3294, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3298, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3300, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3305, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3307, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3311, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3313, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3318, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3320, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3324, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3326, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3331, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 3333, values_len: 2 }, PropSchema { prop: 46, stride: 2, values_offset: 3335, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 3351, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 3353, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 3357, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 3359, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 3361, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 3363, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3365, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3369, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3371, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3376, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3378, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3382, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3384, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3389, values_len: 2 },
    PropSchema { prop: 28, stride: 20, values_offset: 3391, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3395, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3397, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 3402, values_len: 2 },
    PropSchema { prop: 87, stride: 2, values_offset: 3404, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3407, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3409, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3412, values_len: 2 },
    PropSchema { prop: 87, stride: 2, values_offset: 3414, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3417, values_len: 2 }, PropSchema { prop: 3, stride: 1, values_offset: 3419, values_len: 3 }, PropSchema { prop: 87, stride: 2, values_offset: 3422, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3425, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 3427, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3431, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3433, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 3438, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 3440, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 3443, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 3446, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 3449, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 3451, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 3453, values_len: 3 }, PropSchema { prop: 30, stride: 1, values_offset: 3456, values_len: 2 },
    PropSchema { prop: 30, stride: 1, values_offset: 3458, values_len: 2 }, PropSchema { prop: 30, stride: 1, values_offset: 3460, values_len: 2 }, PropSchema { prop: 30, stride: 1, values_offset: 3462, values_len: 2 }, PropSchema { prop: 30, stride: 1, values_offset: 3464, values_len: 2 },
    PropSchema { prop: 30, stride: 1, values_offset: 3466, values_len: 2 }, PropSchema { prop: 65, stride: 1, values_offset: 3468, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3484, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3500, values_len: 16 },
    PropSchema { prop: 65, stride: 1, values_offset: 3516, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3532, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3548, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3564, values_len: 16 },
    PropSchema { prop: 65, stride: 1, values_offset: 3580, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3596, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3612, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3628, values_len: 16 },
    PropSchema { prop: 65, stride: 1, values_offset: 3644, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3660, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3676, values_len: 16 }, PropSchema { prop: 65, stride: 1, values_offset: 3692, values_len: 16 },
    PropSchema { prop: 65, stride: 1, values_offset: 3708, values_len: 16 }, PropSchema { prop: 28, stride: 1, values_offset: 3724, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3728, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3732, values_len: 4 },
    PropSchema { prop: 28, stride: 1, values_offset: 3736, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3740, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3744, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3748, values_len: 4 },
    PropSchema { prop: 28, stride: 1, values_offset: 3752, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3756, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3760, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3764, values_len: 4 },
    PropSchema { prop: 28, stride: 1, values_offset: 3768, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3772, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3776, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 3780, values_len: 4 },
    PropSchema { prop: 28, stride: 1, values_offset: 3784, values_len: 4 }, PropSchema { prop: 28, stride: 20, values_offset: 3788, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 3792, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 3794, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 3799, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3801, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3804, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3806, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3809, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3811, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3814, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3816, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3819, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3821, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3824, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3826, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3829, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3831, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3834, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3836, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3839, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3841, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3844, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3846, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3849, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3851, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3854, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3856, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3859, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3861, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3864, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3866, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3869, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3871, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3874, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3876, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3879, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3881, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3884, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3886, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3889, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3891, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3894, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3896, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3899, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3901, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3904, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3906, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3909, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3911, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3914, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3916, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 3919, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 3921, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 3924, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 3926, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 3930, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 3932, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 3934, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 3936, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 3940, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 3942, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 3944, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 3946, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 3950, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 3952, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 3954, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 3956, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 3960, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 3962, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 3964, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 3966, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 3970, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 3972, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 3974, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 3976, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 3980, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 3982, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 3984, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 3986, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 3990, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 3992, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 3994, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 3996, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 4000, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4002, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4004, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 4006, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 4010, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4012, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4014, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 4016, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 4020, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4022, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4024, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 4026, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 4028, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 4030, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 4032, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 4034, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 4036, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 4038, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 4040, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 4042, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 4044, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 4046, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 4048, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 4050, values_len: 2 },
    PropSchema { prop: 92, stride: 2, values_offset: 4052, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 4054, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 4056, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 4058, values_len: 2 },
    PropSchema { prop: 80, stride: 4, values_offset: 4060, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 4062, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 4064, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 4066, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 4068, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 4070, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 4072, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 4074, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 4076, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 4078, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 4080, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 4082, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 4084, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 4086, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 4088, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 4090, values_len: 2 },
    PropSchema { prop: 92, stride: 2, values_offset: 4092, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 4094, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 4096, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 4098, values_len: 2 },
    PropSchema { prop: 80, stride: 4, values_offset: 4100, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 4102, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 4104, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 4106, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 4108, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 4110, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 4112, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 4114, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 4116, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 4118, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 4120, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 4122, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 4124, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 4126, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 4130, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 4132, values_len: 2 },
    PropSchema { prop: 56, stride: 2, values_offset: 4134, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4136, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 4138, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 4142, values_len: 2 },
    PropSchema { prop: 38, stride: 4, values_offset: 4144, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4146, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4148, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 4150, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 4154, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 4156, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4158, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4160, values_len: 2 },
    PropSchema { prop: 28, stride: 16, values_offset: 4162, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 4166, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 4168, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4170, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 4172, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 4174, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 4178, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 4180, values_len: 2 },
    PropSchema { prop: 56, stride: 2, values_offset: 4182, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4184, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 4186, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 4190, values_len: 2 },
    PropSchema { prop: 38, stride: 4, values_offset: 4192, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4194, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4196, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 4198, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 4202, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 4204, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4206, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4208, values_len: 2 },
    PropSchema { prop: 28, stride: 16, values_offset: 4210, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 4214, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 4216, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4218, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 4220, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 4222, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 4226, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 4228, values_len: 2 },
    PropSchema { prop: 56, stride: 2, values_offset: 4230, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4232, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 4234, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 4238, values_len: 2 },
    PropSchema { prop: 38, stride: 4, values_offset: 4240, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 4242, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 4244, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 4246, values_len: 6 },
    PropSchema { prop: 19, stride: 32, values_offset: 4252, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 4254, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 4256, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 4258, values_len: 2 },
    PropSchema { prop: 89, stride: 2, values_offset: 4260, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 4262, values_len: 2 }, PropSchema { prop: 0, stride: 1, values_offset: 4264, values_len: 6 }, PropSchema { prop: 87, stride: 2, values_offset: 4270, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 4273, values_len: 2 }, PropSchema { prop: 3, stride: 1, values_offset: 4275, values_len: 3 }, PropSchema { prop: 28, stride: 20, values_offset: 4278, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4282, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 4284, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 4289, values_len: 2 }, PropSchema { prop: 0, stride: 1, values_offset: 4291, values_len: 2 }, PropSchema { prop: 0, stride: 2, values_offset: 4293, values_len: 5 },
    PropSchema { prop: 30, stride: 1, values_offset: 4298, values_len: 2 }, PropSchema { prop: 30, stride: 1, values_offset: 4300, values_len: 2 }, PropSchema { prop: 0, stride: 1, values_offset: 4302, values_len: 4 }, PropSchema { prop: 11, stride: 6, values_offset: 4306, values_len: 2 },
    PropSchema { prop: 28, stride: 1, values_offset: 4308, values_len: 6 }, PropSchema { prop: 11, stride: 6, values_offset: 4314, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 4316, values_len: 6 }, PropSchema { prop: 0, stride: 1, values_offset: 4322, values_len: 4 },
    PropSchema { prop: 0, stride: 1, values_offset: 4326, values_len: 4 }, PropSchema { prop: 3, stride: 1, values_offset: 4330, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 4333, values_len: 6 }, PropSchema { prop: 64, stride: 1, values_offset: 4339, values_len: 2 },
    PropSchema { prop: 28, stride: 1, values_offset: 4341, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4347, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4353, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4359, values_len: 6 },
    PropSchema { prop: 28, stride: 1, values_offset: 4365, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4371, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4377, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4383, values_len: 6 },
    PropSchema { prop: 28, stride: 1, values_offset: 4389, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4395, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4401, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4407, values_len: 6 },
    PropSchema { prop: 28, stride: 1, values_offset: 4413, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4419, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4425, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4431, values_len: 6 },
    PropSchema { prop: 28, stride: 1, values_offset: 4437, values_len: 6 }, PropSchema { prop: 28, stride: 1, values_offset: 4443, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4447, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4451, values_len: 4 },
    PropSchema { prop: 28, stride: 1, values_offset: 4455, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4459, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4463, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4467, values_len: 4 },
    PropSchema { prop: 28, stride: 1, values_offset: 4471, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4475, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4479, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4483, values_len: 4 },
    PropSchema { prop: 28, stride: 1, values_offset: 4487, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4491, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4495, values_len: 4 }, PropSchema { prop: 28, stride: 1, values_offset: 4499, values_len: 4 },
    PropSchema { prop: 28, stride: 1, values_offset: 4503, values_len: 4 }, PropSchema { prop: 28, stride: 20, values_offset: 4507, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4511, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4513, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4518, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4520, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4524, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4526, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4531, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4533, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4537, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4539, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4544, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4546, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4550, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4552, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4557, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4559, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4563, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4565, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4570, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4572, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4576, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4578, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4583, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4585, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4589, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4591, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4596, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4598, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4602, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4604, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4609, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4611, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4615, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4617, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4622, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4624, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4628, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4630, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4635, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4637, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4641, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4643, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4648, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4650, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4654, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4656, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4661, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4663, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4667, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4669, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4674, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4676, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4680, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4682, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4687, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4689, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4693, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4695, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4700, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4702, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 4706, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4708, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 4713, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4715, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 4718, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4720, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 4723, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4725, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 4728, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4730, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 4733, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4735, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 4738, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4740, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 4743, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4745, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 4748, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4750, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 4753, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4755, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 4758, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4760, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 4763, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4765, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 4768, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4770, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 4773, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4775, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 4778, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4780, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 4783, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4785, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 4788, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 4790, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 4793, values_len: 2 }, PropSchema { prop: 0, stride: 1, values_offset: 4795, values_len: 26 }, PropSchema { prop: 23, stride: 3, values_offset: 4821, values_len: 4 }, PropSchema { prop: 37, stride: 1, values_offset: 4825, values_len: 3 },
    PropSchema { prop: 37, stride: 1, values_offset: 4828, values_len: 3 }, PropSchema { prop: 28, stride: 8, values_offset: 4831, values_len: 4 }, PropSchema { prop: 40, stride: 2, values_offset: 4835, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4839, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 4841, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4843, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4845, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4847, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 4849, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4851, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4853, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4855, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 4857, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4859, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4861, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4863, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 4865, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4867, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4869, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4871, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 4873, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4875, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4877, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4879, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 4881, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4885, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 4887, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4891, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 4893, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4897, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 4899, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4903, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 4905, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4909, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 4911, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4915, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 4917, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4921, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 4923, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4927, values_len: 2 },
    PropSchema { prop: 28, stride: 2, values_offset: 4929, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4933, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 4935, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4939, values_len: 2 },
    PropSchema { prop: 60, stride: 2, values_offset: 4941, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 4945, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 4947, values_len: 2 }, PropSchema { prop: 0, stride: 6, values_offset: 4949, values_len: 2 },
    PropSchema { prop: 45, stride: 2, values_offset: 4951, values_len: 3 }, PropSchema { prop: 81, stride: 1, values_offset: 4954, values_len: 2 }, PropSchema { prop: 20, stride: 1, values_offset: 4956, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4958, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 4962, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4964, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 4969, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4971, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 4975, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4977, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 4982, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4984, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 4988, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 4990, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 4995, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 4997, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5001, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5003, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5008, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5010, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5014, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5016, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5021, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5023, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5027, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5029, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5034, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5036, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5040, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5042, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5047, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5049, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5053, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5055, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5060, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5062, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5066, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5068, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5073, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5075, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5079, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5081, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5086, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5088, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5092, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5094, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5099, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5101, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5105, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5107, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5112, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5114, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5118, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5120, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5125, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5127, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5131, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5133, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5138, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5140, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 5143, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5145, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 5148, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5150, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 5153, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5155, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 5158, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5160, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 5163, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5165, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 5168, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5170, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 5173, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5175, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 5178, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5180, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 5183, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5185, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 5188, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5190, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 5193, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5195, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 5198, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5200, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 5203, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 5205, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 5208, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5211, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 5214, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5216, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 5218, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5221, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 5224, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5227, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 5230, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5232, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 5234, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5237, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 5240, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5243, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 5246, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5248, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 5250, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5253, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 5256, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5259, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 5262, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5264, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 5266, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5269, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 5272, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5275, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 5278, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5280, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 5282, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5285, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 5288, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5291, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 5294, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5296, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 5298, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5301, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 5304, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5307, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 5310, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5312, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 5314, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5317, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 5320, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5323, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 5326, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5328, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 5330, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5333, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 5336, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5339, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 5342, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5344, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 5346, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5349, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 5352, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5355, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 5358, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5360, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 5362, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5365, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 5368, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5371, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 5374, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5376, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 5378, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5381, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 5384, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5387, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 5390, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5392, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 5394, values_len: 3 }, PropSchema { prop: 22, stride: 108, values_offset: 5397, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 5400, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5403, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 5406, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5408, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 5410, values_len: 3 }, PropSchema { prop: 7, stride: 16, values_offset: 5413, values_len: 2 },
    PropSchema { prop: 18, stride: 2, values_offset: 5415, values_len: 8 }, PropSchema { prop: 92, stride: 1, values_offset: 5423, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 5425, values_len: 4 }, PropSchema { prop: 28, stride: 2, values_offset: 5429, values_len: 6 },
    PropSchema { prop: 56, stride: 1, values_offset: 5435, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 5437, values_len: 4 }, PropSchema { prop: 47, stride: 1, values_offset: 5441, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 5443, values_len: 4 },
    PropSchema { prop: 47, stride: 1, values_offset: 5447, values_len: 2 }, PropSchema { prop: 27, stride: 4, values_offset: 5449, values_len: 3 }, PropSchema { prop: 28, stride: 1, values_offset: 5452, values_len: 4 }, PropSchema { prop: 28, stride: 4, values_offset: 5456, values_len: 4 },
    PropSchema { prop: 32, stride: 2, values_offset: 5460, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 5462, values_len: 2 }, PropSchema { prop: 28, stride: 1, values_offset: 5464, values_len: 4 }, PropSchema { prop: 2, stride: 8, values_offset: 5468, values_len: 4 },
    PropSchema { prop: 28, stride: 2, values_offset: 5472, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 5476, values_len: 2 }, PropSchema { prop: 31, stride: 2, values_offset: 5478, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5480, values_len: 2 },
    PropSchema { prop: 31, stride: 2, values_offset: 5482, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5484, values_len: 2 }, PropSchema { prop: 31, stride: 2, values_offset: 5486, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5488, values_len: 2 },
    PropSchema { prop: 31, stride: 2, values_offset: 5490, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5492, values_len: 2 }, PropSchema { prop: 31, stride: 2, values_offset: 5494, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5496, values_len: 2 },
    PropSchema { prop: 31, stride: 2, values_offset: 5498, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5500, values_len: 2 }, PropSchema { prop: 31, stride: 2, values_offset: 5502, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5504, values_len: 2 },
    PropSchema { prop: 31, stride: 2, values_offset: 5506, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5508, values_len: 2 }, PropSchema { prop: 31, stride: 2, values_offset: 5510, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5512, values_len: 2 },
    PropSchema { prop: 31, stride: 2, values_offset: 5514, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5516, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 5518, values_len: 4 }, PropSchema { prop: 47, stride: 4, values_offset: 5522, values_len: 2 },
    PropSchema { prop: 72, stride: 2, values_offset: 5524, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5526, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 5528, values_len: 4 }, PropSchema { prop: 47, stride: 4, values_offset: 5532, values_len: 2 },
    PropSchema { prop: 72, stride: 2, values_offset: 5534, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5536, values_len: 2 }, PropSchema { prop: 0, stride: 1, values_offset: 5538, values_len: 4 }, PropSchema { prop: 3, stride: 1, values_offset: 5542, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 5545, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 5548, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 5551, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 5554, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 5557, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 5560, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 5563, values_len: 3 }, PropSchema { prop: 0, stride: 1, values_offset: 5566, values_len: 26 },
    PropSchema { prop: 0, stride: 1, values_offset: 5592, values_len: 26 }, PropSchema { prop: 87, stride: 2, values_offset: 5618, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 5621, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5623, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 5626, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 5628, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 5630, values_len: 2 }, PropSchema { prop: 22, stride: 16, values_offset: 5632, values_len: 2 },
    PropSchema { prop: 52, stride: 8, values_offset: 5634, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 5636, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 5638, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 5640, values_len: 2 },
    PropSchema { prop: 22, stride: 16, values_offset: 5642, values_len: 2 }, PropSchema { prop: 52, stride: 8, values_offset: 5644, values_len: 2 }, PropSchema { prop: 80, stride: 4, values_offset: 5646, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 5648, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 5650, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 5652, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 5656, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 5658, values_len: 2 },
    PropSchema { prop: 64, stride: 2, values_offset: 5660, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5662, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 5664, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 5668, values_len: 2 },
    PropSchema { prop: 56, stride: 4, values_offset: 5670, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 5672, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 5674, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 5676, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 5680, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 5682, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 5684, values_len: 2 }, PropSchema { prop: 28, stride: 8, values_offset: 5686, values_len: 4 },
    PropSchema { prop: 41, stride: 4, values_offset: 5690, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 5692, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 5694, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5696, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5700, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5702, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5707, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5709, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5713, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5715, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5720, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 5722, values_len: 3 },
    PropSchema { prop: 28, stride: 2, values_offset: 5725, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 5729, values_len: 2 }, PropSchema { prop: 27, stride: 8, values_offset: 5731, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 5734, values_len: 4 },
    PropSchema { prop: 64, stride: 1, values_offset: 5738, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 5740, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 5744, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 5746, values_len: 2 },
    PropSchema { prop: 56, stride: 2, values_offset: 5748, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 5750, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 5752, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 5756, values_len: 2 },
    PropSchema { prop: 38, stride: 4, values_offset: 5758, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 5760, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 5762, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 5764, values_len: 16 },
    PropSchema { prop: 92, stride: 1, values_offset: 5780, values_len: 2 }, PropSchema { prop: 65, stride: 2, values_offset: 5782, values_len: 16 }, PropSchema { prop: 92, stride: 1, values_offset: 5798, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 5800, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 5804, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 5806, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 5810, values_len: 2 }, PropSchema { prop: 49, stride: 1, values_offset: 5812, values_len: 4 },
    PropSchema { prop: 57, stride: 1, values_offset: 5816, values_len: 12 }, PropSchema { prop: 49, stride: 1, values_offset: 5828, values_len: 4 }, PropSchema { prop: 46, stride: 1, values_offset: 5832, values_len: 9 }, PropSchema { prop: 63, stride: 1, values_offset: 5841, values_len: 16 },
    PropSchema { prop: 28, stride: 6, values_offset: 5857, values_len: 4 }, PropSchema { prop: 39, stride: 1, values_offset: 5861, values_len: 6 }, PropSchema { prop: 28, stride: 6, values_offset: 5867, values_len: 4 }, PropSchema { prop: 39, stride: 1, values_offset: 5871, values_len: 6 },
    PropSchema { prop: 10, stride: 1, values_offset: 5877, values_len: 5 }, PropSchema { prop: 28, stride: 20, values_offset: 5882, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 5886, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5888, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 5893, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 5895, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 5898, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5901, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 5904, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5906, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 5908, values_len: 3 }, PropSchema { prop: 87, stride: 2, values_offset: 5911, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 5914, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5916, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 5919, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 5921, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 5925, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5927, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 5932, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 5934, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 5937, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5940, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 5943, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5945, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 5947, values_len: 3 }, PropSchema { prop: 28, stride: 20, values_offset: 5950, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 5954, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 5956, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 5961, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 5963, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 5966, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 5968, values_len: 2 },
    PropSchema { prop: 27, stride: 8, values_offset: 5970, values_len: 3 }, PropSchema { prop: 28, stride: 2, values_offset: 5973, values_len: 4 }, PropSchema { prop: 64, stride: 1, values_offset: 5977, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 5979, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 5982, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 5985, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 5988, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 5990, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 5992, values_len: 3 }, PropSchema { prop: 9, stride: 4, values_offset: 5995, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 5999, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6001, values_len: 2 },
    PropSchema { prop: 9, stride: 4, values_offset: 6003, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6007, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6009, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6011, values_len: 4 },
    PropSchema { prop: 47, stride: 2, values_offset: 6015, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6017, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6019, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6023, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 6025, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6027, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6031, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6033, values_len: 2 },
    PropSchema { prop: 9, stride: 4, values_offset: 6035, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6039, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6041, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6043, values_len: 4 },
    PropSchema { prop: 47, stride: 2, values_offset: 6047, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6049, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6051, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6055, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 6057, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6059, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6063, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6065, values_len: 2 },
    PropSchema { prop: 9, stride: 4, values_offset: 6067, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6071, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6073, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6075, values_len: 4 },
    PropSchema { prop: 47, stride: 2, values_offset: 6079, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6081, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6083, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6087, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 6089, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6091, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6095, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6097, values_len: 2 },
    PropSchema { prop: 9, stride: 4, values_offset: 6099, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6103, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6105, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6107, values_len: 4 },
    PropSchema { prop: 47, stride: 2, values_offset: 6111, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6113, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6115, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6119, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 6121, values_len: 2 }, PropSchema { prop: 9, stride: 4, values_offset: 6123, values_len: 4 }, PropSchema { prop: 47, stride: 2, values_offset: 6127, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6129, values_len: 2 },
    PropSchema { prop: 47, stride: 1, values_offset: 6131, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6133, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6135, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6137, values_len: 2 },
    PropSchema { prop: 47, stride: 1, values_offset: 6139, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6141, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6143, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6145, values_len: 2 },
    PropSchema { prop: 47, stride: 1, values_offset: 6147, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6149, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6151, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6153, values_len: 2 },
    PropSchema { prop: 47, stride: 1, values_offset: 6155, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6157, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6159, values_len: 2 }, PropSchema { prop: 47, stride: 1, values_offset: 6161, values_len: 2 },
    PropSchema { prop: 47, stride: 1, values_offset: 6163, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 6165, values_len: 6 }, PropSchema { prop: 92, stride: 1, values_offset: 6171, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 6173, values_len: 6 },
    PropSchema { prop: 92, stride: 1, values_offset: 6179, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 6181, values_len: 6 }, PropSchema { prop: 92, stride: 1, values_offset: 6187, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 6189, values_len: 6 },
    PropSchema { prop: 92, stride: 1, values_offset: 6195, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 6197, values_len: 6 }, PropSchema { prop: 92, stride: 1, values_offset: 6203, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 6205, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 6208, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6210, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 6214, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6216, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 6221, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6223, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 6226, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 6229, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 6232, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6234, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6236, values_len: 3 }, PropSchema { prop: 87, stride: 2, values_offset: 6239, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 6242, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6244, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 6248, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6250, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 6255, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6257, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 6260, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 6263, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 6266, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6268, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6270, values_len: 3 }, PropSchema { prop: 87, stride: 2, values_offset: 6273, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 6276, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6278, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 6282, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6284, values_len: 5 },
    PropSchema { prop: 92, stride: 1, values_offset: 6289, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6291, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 6294, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 6297, values_len: 3 },
    PropSchema { prop: 89, stride: 6, values_offset: 6300, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6302, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6304, values_len: 3 }, PropSchema { prop: 62, stride: 1, values_offset: 6307, values_len: 5 },
    PropSchema { prop: 87, stride: 2, values_offset: 6312, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6315, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6317, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 6321, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 6323, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6328, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6330, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 6333, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 6336, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 6339, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6341, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6343, values_len: 3 },
    PropSchema { prop: 87, stride: 2, values_offset: 6346, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6349, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6351, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 6355, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 6357, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6362, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6364, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 6367, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 6370, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 6373, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6375, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6377, values_len: 3 },
    PropSchema { prop: 87, stride: 2, values_offset: 6380, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6383, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6385, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 6389, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 6391, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6396, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6398, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 6401, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 6404, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 6407, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6409, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6411, values_len: 3 },
    PropSchema { prop: 87, stride: 2, values_offset: 6414, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6417, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6419, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 6423, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 6425, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6430, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6432, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 6435, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 6438, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 6441, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6443, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6445, values_len: 3 },
    PropSchema { prop: 87, stride: 2, values_offset: 6448, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6451, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6453, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 6457, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 6459, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6464, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6466, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 6469, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 6472, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 6475, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6477, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6479, values_len: 3 },
    PropSchema { prop: 87, stride: 2, values_offset: 6482, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6485, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6487, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 6491, values_len: 2 },
    PropSchema { prop: 68, stride: 2, values_offset: 6493, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6498, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6500, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 6503, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 6506, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 6509, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6511, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6513, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 6516, values_len: 3 }, PropSchema { prop: 87, stride: 2, values_offset: 6519, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6522, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6524, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6528, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6530, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6535, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6537, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 6540, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 6543, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 6546, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6548, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 6550, values_len: 3 }, PropSchema { prop: 87, stride: 2, values_offset: 6553, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6556, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6558, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6562, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6564, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6569, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6571, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 6574, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 6577, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 6580, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6582, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 6584, values_len: 3 }, PropSchema { prop: 87, stride: 2, values_offset: 6587, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6590, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6592, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6596, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6598, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6603, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 6605, values_len: 3 },
    PropSchema { prop: 52, stride: 36, values_offset: 6608, values_len: 3 }, PropSchema { prop: 80, stride: 12, values_offset: 6611, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 6614, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 6616, values_len: 2 },
    PropSchema { prop: 93, stride: 1, values_offset: 6618, values_len: 3 }, PropSchema { prop: 63, stride: 6, values_offset: 6621, values_len: 16 }, PropSchema { prop: 66, stride: 2, values_offset: 6637, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6640, values_len: 2 },
    PropSchema { prop: 28, stride: 96, values_offset: 6642, values_len: 4 }, PropSchema { prop: 63, stride: 6, values_offset: 6646, values_len: 16 }, PropSchema { prop: 66, stride: 2, values_offset: 6662, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6665, values_len: 2 },
    PropSchema { prop: 19, stride: 64, values_offset: 6667, values_len: 2 }, PropSchema { prop: 22, stride: 32, values_offset: 6669, values_len: 2 }, PropSchema { prop: 52, stride: 16, values_offset: 6671, values_len: 2 }, PropSchema { prop: 80, stride: 8, values_offset: 6673, values_len: 2 },
    PropSchema { prop: 89, stride: 4, values_offset: 6675, values_len: 2 }, PropSchema { prop: 92, stride: 2, values_offset: 6677, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 6679, values_len: 2 }, PropSchema { prop: 6, stride: 1, values_offset: 6681, values_len: 2 },
    PropSchema { prop: 8, stride: 4, values_offset: 6683, values_len: 2 }, PropSchema { prop: 70, stride: 2, values_offset: 6685, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6687, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6689, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6693, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6695, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6700, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6702, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6706, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6708, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6713, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6715, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6719, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6721, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6726, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6728, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6732, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6734, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6739, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6741, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6745, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6747, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6752, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6754, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6758, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6760, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6765, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6767, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6771, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6773, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6778, values_len: 2 }, PropSchema { prop: 28, stride: 20, values_offset: 6780, values_len: 4 },
    PropSchema { prop: 30, stride: 10, values_offset: 6784, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 6786, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 6791, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 6793, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 6796, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 6798, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6801, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 6803, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 6806, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 6808, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6811, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 6813, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 6816, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 6818, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6821, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 6823, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 6826, values_len: 2 }, PropSchema { prop: 87, stride: 2, values_offset: 6828, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 6831, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6833, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 6837, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 6839, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 6841, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 6843, values_len: 2 },
    PropSchema { prop: 28, stride: 16, values_offset: 6845, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6849, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 6851, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 6853, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 6855, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6857, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6861, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 6863, values_len: 2 },
    PropSchema { prop: 56, stride: 2, values_offset: 6865, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 6867, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6869, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6873, values_len: 2 },
    PropSchema { prop: 38, stride: 4, values_offset: 6875, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 6877, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 6879, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6881, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 6885, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 6887, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 6889, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 6891, values_len: 2 },
    PropSchema { prop: 28, stride: 16, values_offset: 6893, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6897, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 6899, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 6901, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 6903, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6905, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6909, values_len: 2 }, PropSchema { prop: 38, stride: 4, values_offset: 6911, values_len: 2 },
    PropSchema { prop: 56, stride: 2, values_offset: 6913, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 6915, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6917, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6921, values_len: 2 },
    PropSchema { prop: 38, stride: 4, values_offset: 6923, values_len: 2 }, PropSchema { prop: 56, stride: 2, values_offset: 6925, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 6927, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6929, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 6933, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 6935, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 6937, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6939, values_len: 2 },
    PropSchema { prop: 28, stride: 16, values_offset: 6941, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6945, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 6947, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 6949, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 6951, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6953, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6957, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 6959, values_len: 2 },
    PropSchema { prop: 64, stride: 2, values_offset: 6961, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6963, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6965, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6969, values_len: 2 },
    PropSchema { prop: 56, stride: 4, values_offset: 6971, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 6973, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6975, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 6977, values_len: 4 },
    PropSchema { prop: 30, stride: 8, values_offset: 6981, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 6983, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 6985, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 6987, values_len: 2 },
    PropSchema { prop: 28, stride: 16, values_offset: 6989, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 6993, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 6995, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 6997, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 6999, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 7001, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 7005, values_len: 2 }, PropSchema { prop: 56, stride: 4, values_offset: 7007, values_len: 2 },
    PropSchema { prop: 64, stride: 2, values_offset: 7009, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7011, values_len: 2 }, PropSchema { prop: 28, stride: 16, values_offset: 7013, values_len: 4 }, PropSchema { prop: 30, stride: 8, values_offset: 7017, values_len: 2 },
    PropSchema { prop: 56, stride: 4, values_offset: 7019, values_len: 2 }, PropSchema { prop: 64, stride: 2, values_offset: 7021, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7023, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7025, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 7027, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7029, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7031, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7033, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 7035, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7037, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7039, values_len: 2 }, PropSchema { prop: 47, stride: 2, values_offset: 7041, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 7043, values_len: 2 }, PropSchema { prop: 47, stride: 2, values_offset: 7045, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 7047, values_len: 2 }, PropSchema { prop: 47, stride: 2, values_offset: 7049, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 7051, values_len: 2 }, PropSchema { prop: 47, stride: 2, values_offset: 7053, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 7055, values_len: 2 }, PropSchema { prop: 47, stride: 2, values_offset: 7057, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 7059, values_len: 2 }, PropSchema { prop: 47, stride: 2, values_offset: 7061, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 7063, values_len: 2 }, PropSchema { prop: 47, stride: 2, values_offset: 7065, values_len: 2 },
    PropSchema { prop: 64, stride: 1, values_offset: 7067, values_len: 2 }, PropSchema { prop: 47, stride: 2, values_offset: 7069, values_len: 2 }, PropSchema { prop: 64, stride: 1, values_offset: 7071, values_len: 2 }, PropSchema { prop: 28, stride: 6, values_offset: 7073, values_len: 4 },
    PropSchema { prop: 87, stride: 2, values_offset: 7077, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7080, values_len: 2 }, PropSchema { prop: 28, stride: 6, values_offset: 7082, values_len: 4 }, PropSchema { prop: 87, stride: 2, values_offset: 7086, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 7089, values_len: 2 }, PropSchema { prop: 28, stride: 6, values_offset: 7091, values_len: 4 }, PropSchema { prop: 87, stride: 2, values_offset: 7095, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7098, values_len: 2 },
    PropSchema { prop: 28, stride: 6, values_offset: 7100, values_len: 4 }, PropSchema { prop: 87, stride: 2, values_offset: 7104, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7107, values_len: 2 }, PropSchema { prop: 28, stride: 6, values_offset: 7109, values_len: 4 },
    PropSchema { prop: 87, stride: 2, values_offset: 7113, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7116, values_len: 2 }, PropSchema { prop: 28, stride: 6, values_offset: 7118, values_len: 4 }, PropSchema { prop: 87, stride: 2, values_offset: 7122, values_len: 3 },
    PropSchema { prop: 92, stride: 1, values_offset: 7125, values_len: 2 }, PropSchema { prop: 28, stride: 6, values_offset: 7127, values_len: 4 }, PropSchema { prop: 87, stride: 2, values_offset: 7131, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7134, values_len: 2 },
    PropSchema { prop: 28, stride: 6, values_offset: 7136, values_len: 4 }, PropSchema { prop: 87, stride: 2, values_offset: 7140, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7143, values_len: 2 }, PropSchema { prop: 12, stride: 8, values_offset: 7145, values_len: 4 },
    PropSchema { prop: 28, stride: 2, values_offset: 7149, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 7153, values_len: 2 }, PropSchema { prop: 12, stride: 8, values_offset: 7155, values_len: 4 }, PropSchema { prop: 28, stride: 2, values_offset: 7159, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 7163, values_len: 2 }, PropSchema { prop: 12, stride: 8, values_offset: 7165, values_len: 4 }, PropSchema { prop: 28, stride: 2, values_offset: 7169, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 7173, values_len: 2 },
    PropSchema { prop: 12, stride: 8, values_offset: 7175, values_len: 4 }, PropSchema { prop: 28, stride: 2, values_offset: 7179, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 7183, values_len: 2 }, PropSchema { prop: 12, stride: 8, values_offset: 7185, values_len: 4 },
    PropSchema { prop: 28, stride: 2, values_offset: 7189, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 7193, values_len: 2 }, PropSchema { prop: 12, stride: 8, values_offset: 7195, values_len: 4 }, PropSchema { prop: 28, stride: 2, values_offset: 7199, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 7203, values_len: 2 }, PropSchema { prop: 12, stride: 8, values_offset: 7205, values_len: 4 }, PropSchema { prop: 28, stride: 2, values_offset: 7209, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 7213, values_len: 2 },
    PropSchema { prop: 12, stride: 8, values_offset: 7215, values_len: 4 }, PropSchema { prop: 28, stride: 2, values_offset: 7219, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 7223, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 7225, values_len: 6 },
    PropSchema { prop: 64, stride: 2, values_offset: 7231, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7233, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 7235, values_len: 6 }, PropSchema { prop: 64, stride: 2, values_offset: 7241, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 7243, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 7245, values_len: 6 }, PropSchema { prop: 64, stride: 2, values_offset: 7251, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7253, values_len: 2 },
    PropSchema { prop: 28, stride: 4, values_offset: 7255, values_len: 6 }, PropSchema { prop: 64, stride: 2, values_offset: 7261, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7263, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 7265, values_len: 6 },
    PropSchema { prop: 64, stride: 2, values_offset: 7271, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7273, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 7275, values_len: 6 }, PropSchema { prop: 64, stride: 2, values_offset: 7281, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 7283, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 7285, values_len: 6 }, PropSchema { prop: 64, stride: 2, values_offset: 7291, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7293, values_len: 2 },
    PropSchema { prop: 28, stride: 4, values_offset: 7295, values_len: 6 }, PropSchema { prop: 64, stride: 2, values_offset: 7301, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7303, values_len: 2 }, PropSchema { prop: 1, stride: 20, values_offset: 7305, values_len: 2 },
    PropSchema { prop: 82, stride: 4, values_offset: 7307, values_len: 5 }, PropSchema { prop: 91, stride: 2, values_offset: 7312, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7314, values_len: 2 }, PropSchema { prop: 82, stride: 4, values_offset: 7316, values_len: 5 },
    PropSchema { prop: 91, stride: 2, values_offset: 7321, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7323, values_len: 2 }, PropSchema { prop: 82, stride: 4, values_offset: 7325, values_len: 5 }, PropSchema { prop: 91, stride: 2, values_offset: 7330, values_len: 2 },
    PropSchema { prop: 92, stride: 1, values_offset: 7332, values_len: 2 }, PropSchema { prop: 0, stride: 2, values_offset: 7334, values_len: 26 }, PropSchema { prop: 4, stride: 1, values_offset: 7360, values_len: 2 }, PropSchema { prop: 4, stride: 1, values_offset: 7362, values_len: 2 },
    PropSchema { prop: 28, stride: 4, values_offset: 7364, values_len: 4 }, PropSchema { prop: 29, stride: 1, values_offset: 7368, values_len: 4 }, PropSchema { prop: 28, stride: 4, values_offset: 7372, values_len: 4 }, PropSchema { prop: 29, stride: 1, values_offset: 7376, values_len: 4 },
    PropSchema { prop: 28, stride: 4, values_offset: 7380, values_len: 4 }, PropSchema { prop: 67, stride: 1, values_offset: 7384, values_len: 4 }, PropSchema { prop: 28, stride: 8, values_offset: 7388, values_len: 4 }, PropSchema { prop: 83, stride: 2, values_offset: 7392, values_len: 4 },
    PropSchema { prop: 92, stride: 1, values_offset: 7396, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 7398, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 7402, values_len: 2 }, PropSchema { prop: 28, stride: 4, values_offset: 7404, values_len: 4 },
    PropSchema { prop: 30, stride: 2, values_offset: 7408, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7410, values_len: 2 }, PropSchema { prop: 92, stride: 1, values_offset: 7412, values_len: 2 }, PropSchema { prop: 3, stride: 1, values_offset: 7414, values_len: 3 },
    PropSchema { prop: 28, stride: 20, values_offset: 7417, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 7421, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 7423, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 7428, values_len: 2 },
    PropSchema { prop: 87, stride: 2, values_offset: 7430, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7433, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 7435, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 7438, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 7441, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 7444, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 7446, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 7448, values_len: 3 },
    PropSchema { prop: 28, stride: 20, values_offset: 7451, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 7455, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 7457, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 7462, values_len: 2 },
    PropSchema { prop: 87, stride: 2, values_offset: 7464, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7467, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 7469, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 7472, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 7475, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 7478, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 7480, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 7482, values_len: 3 },
    PropSchema { prop: 28, stride: 20, values_offset: 7485, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 7489, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 7491, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 7496, values_len: 2 },
    PropSchema { prop: 87, stride: 2, values_offset: 7498, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7501, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 7503, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 7506, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 7509, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 7512, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 7514, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 7516, values_len: 3 },
    PropSchema { prop: 28, stride: 20, values_offset: 7519, values_len: 4 }, PropSchema { prop: 30, stride: 10, values_offset: 7523, values_len: 2 }, PropSchema { prop: 68, stride: 2, values_offset: 7525, values_len: 5 }, PropSchema { prop: 92, stride: 1, values_offset: 7530, values_len: 2 },
    PropSchema { prop: 87, stride: 2, values_offset: 7532, values_len: 3 }, PropSchema { prop: 92, stride: 1, values_offset: 7535, values_len: 2 }, PropSchema { prop: 22, stride: 108, values_offset: 7537, values_len: 3 }, PropSchema { prop: 52, stride: 36, values_offset: 7540, values_len: 3 },
    PropSchema { prop: 80, stride: 12, values_offset: 7543, values_len: 3 }, PropSchema { prop: 89, stride: 6, values_offset: 7546, values_len: 2 }, PropSchema { prop: 92, stride: 3, values_offset: 7548, values_len: 2 }, PropSchema { prop: 93, stride: 1, values_offset: 7550, values_len: 3 },
    PropSchema { prop: 3, stride: 1, values_offset: 7553, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 7556, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 7559, values_len: 3 }, PropSchema { prop: 3, stride: 1, values_offset: 7562, values_len: 3 },
    PropSchema { prop: 13, stride: 8, values_offset: 7565, values_len: 2 }, PropSchema { prop: 28, stride: 2, values_offset: 7567, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 7571, values_len: 2 }, PropSchema { prop: 14, stride: 24, values_offset: 7573, values_len: 2 },
    PropSchema { prop: 57, stride: 2, values_offset: 7575, values_len: 12 }, PropSchema { prop: 86, stride: 1, values_offset: 7587, values_len: 2 }, PropSchema { prop: 55, stride: 6, values_offset: 7589, values_len: 2 }, PropSchema { prop: 85, stride: 1, values_offset: 7591, values_len: 6 },
    PropSchema { prop: 28, stride: 8, values_offset: 7597, values_len: 4 }, PropSchema { prop: 55, stride: 4, values_offset: 7601, values_len: 2 }, PropSchema { prop: 90, stride: 1, values_offset: 7603, values_len: 4 }, PropSchema { prop: 92, stride: 1, values_offset: 7607, values_len: 2 },
    PropSchema { prop: 7, stride: 81, values_offset: 7609, values_len: 2 }, PropSchema { prop: 22, stride: 27, values_offset: 7611, values_len: 3 }, PropSchema { prop: 52, stride: 9, values_offset: 7614, values_len: 3 }, PropSchema { prop: 80, stride: 3, values_offset: 7617, values_len: 3 },
    PropSchema { prop: 93, stride: 1, values_offset: 7620, values_len: 3 }, PropSchema { prop: 84, stride: 1, values_offset: 7623, values_len: 2 },
];
pub const PROP_VALUES: [u8; 7625] = [
    126, 69, 126, 69, 148, 150, 151, 0, 1, 0, 1, 0, 1, 0, 1, 0,
    1, 0, 1, 0, 1, 0, 1, 0, 1, 12, 19, 20, 126, 69, 0, 1,
    126, 69, 0, 1, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3,
    4, 5, 6, 7, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3,
    4, 5, 6, 7, 0, 1, 12, 19, 0, 1, 12, 19, 148, 150, 151, 148,
    150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150,
    151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 126, 69, 148, 150, 151, 148,
    150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150,
    151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151,
    148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148,
    150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150,
    151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151,
    148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 1, 12, 19, 20,
    21, 22, 23, 126, 69, 126, 69, 1, 12, 19, 20, 21, 22, 23, 126, 69,
    126, 69, 1, 12, 19, 20, 21, 22, 23, 126, 69, 126, 69, 1, 12, 19,
    20, 21, 22, 23, 126, 69, 126, 69, 1, 12, 19, 20, 21, 22, 23, 126,
    69, 126, 69, 1, 12, 19, 20, 21, 22, 23, 126, 69, 126, 69, 1, 12,
    19, 20, 21, 22, 23, 126, 69, 126, 69, 1, 12, 19, 20, 21, 22, 23,
    126, 69, 126, 69, 1, 12, 19, 20, 21, 22, 23, 126, 69, 126, 69, 1,
    12, 19, 20, 21, 22, 23, 126, 69, 126, 69, 1, 12, 19, 20, 21, 22,
    23, 126, 69, 126, 69, 1, 12, 19, 20, 21, 22, 23, 126, 69, 126, 69,
    1, 12, 19, 20, 21, 22, 23, 126, 69, 126, 69, 1, 12, 19, 20, 21,
    22, 23, 126, 69, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 76, 35,
    111, 77, 36, 71, 37, 75, 42, 149, 82, 47, 51, 38, 33, 101, 127, 128,
    129, 130, 152, 109, 48, 60, 147, 100, 49, 0, 1, 12, 19, 20, 21, 22,
    23, 24, 25, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 15,
    16, 17, 126, 69, 92, 112, 144, 62, 126, 69, 78, 72, 92, 112, 144, 62,
    126, 69, 78, 72, 92, 112, 144, 62, 126, 69, 78, 72, 92, 112, 144, 62,
    126, 69, 78, 72, 92, 112, 144, 62, 126, 69, 78, 72, 92, 112, 144, 62,
    126, 69, 78, 72, 92, 112, 144, 62, 126, 69, 78, 72, 92, 112, 144, 62,
    126, 69, 78, 72, 92, 112, 144, 62, 126, 69, 78, 72, 92, 112, 144, 62,
    126, 69, 78, 72, 92, 112, 144, 62, 126, 69, 78, 72, 92, 112, 144, 62,
    126, 69, 78, 72, 92, 112, 144, 62, 126, 69, 78, 72, 92, 112, 144, 62,
    126, 69, 78, 72, 92, 112, 144, 62, 126, 69, 78, 72, 92, 112, 144, 62,
    126, 69, 78, 72, 92, 112, 144, 62, 126, 69, 78, 72, 126, 69, 94, 64,
    28, 31, 29, 30, 126, 69, 126, 69, 94, 64, 28, 31, 29, 30, 126, 69,
    126, 69, 92, 62, 112, 144, 134, 55, 139, 88, 126, 69, 92, 62, 112, 144,
    134, 55, 92, 62, 112, 144, 134, 55, 126, 69, 91, 119, 92, 112, 144, 62,
    125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120,
    80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97,
    98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69,
    92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144,
    62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39,
    120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81,
    97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126,
    69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112,
    144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125,
    39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80,
    81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98,
    126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92,
    112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 125, 39, 53, 126,
    69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69,
    125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125,
    39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39,
    53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53,
    126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 92, 62, 112, 144,
    134, 55, 91, 119, 126, 69, 92, 112, 144, 62, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 126, 69, 131, 102, 41, 84,
    126, 69, 92, 112, 144, 62, 126, 69, 131, 102, 41, 84, 126, 69, 92, 112,
    144, 62, 126, 69, 131, 102, 41, 84, 126, 69, 92, 112, 144, 62, 126, 69,
    131, 102, 41, 84, 126, 69, 92, 112, 144, 62, 126, 69, 131, 102, 41, 84,
    126, 69, 92, 112, 144, 62, 126, 69, 131, 102, 41, 84, 126, 69, 92, 112,
    144, 62, 126, 69, 131, 102, 41, 84, 126, 69, 92, 112, 144, 62, 126, 69,
    131, 102, 41, 84, 126, 69, 92, 112, 144, 62, 126, 69, 131, 102, 41, 84,
    126, 69, 92, 112, 144, 62, 126, 69, 131, 102, 41, 84, 126, 69, 92, 112,
    144, 62, 126, 69, 131, 102, 41, 84, 126, 69, 92, 112, 144, 62, 126, 69,
    131, 102, 41, 84, 126, 69, 92, 112, 144, 62, 126, 69, 131, 102, 41, 84,
    126, 69, 92, 112, 144, 62, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25,
    2, 3, 4, 5, 6, 7, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    148, 150, 151, 140, 52, 32, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80,
    81, 97, 98, 126, 69, 92, 112, 144, 62, 106, 84, 102, 126, 69, 134, 105,
    90, 134, 105, 90, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3,
    4, 5, 6, 7, 134, 105, 90, 134, 105, 90, 0, 1, 12, 19, 20, 21,
    22, 23, 0, 1, 12, 19, 20, 21, 22, 23, 92, 112, 144, 62, 126, 69,
    0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7,
    126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5,
    6, 7, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3,
    4, 5, 6, 7, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25,
    2, 3, 4, 5, 6, 7, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23,
    24, 25, 2, 3, 4, 5, 6, 7, 126, 69, 0, 1, 12, 19, 20, 21,
    22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 126, 69, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 126, 69, 0, 1,
    12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 126, 69,
    0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7,
    126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5,
    6, 7, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3,
    4, 5, 6, 7, 126, 69, 92, 112, 144, 62, 139, 88, 84, 102, 126, 69,
    126, 69, 92, 112, 144, 62, 126, 69, 94, 64, 28, 31, 29, 30, 113, 115,
    96, 93, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126,
    69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144,
    62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92,
    112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126,
    69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144,
    62, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2,
    3, 4, 5, 6, 7, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22,
    23, 24, 25, 2, 3, 4, 5, 6, 7, 126, 69, 126, 69, 0, 1, 12,
    19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 126, 69, 126,
    69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6,
    7, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2,
    3, 4, 5, 6, 7, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22,
    23, 24, 25, 2, 3, 4, 5, 6, 7, 126, 69, 126, 69, 0, 1, 12,
    19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 126, 69, 126,
    69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6,
    7, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2,
    3, 4, 5, 6, 7, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22,
    23, 24, 25, 2, 3, 4, 5, 6, 7, 126, 69, 126, 69, 0, 1, 12,
    19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 126, 69, 126,
    69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6,
    7, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2,
    3, 4, 5, 6, 7, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144,
    62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92,
    112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126,
    69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144,
    62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92,
    112, 144, 62, 126, 69, 70, 143, 40, 92, 112, 144, 62, 126, 69, 126, 69,
    92, 112, 144, 62, 139, 88, 84, 102, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 126, 69, 70, 143,
    40, 92, 112, 144, 62, 126, 69, 1, 12, 19, 20, 21, 22, 23, 24, 125,
    39, 53, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126,
    69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87,
    122, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6,
    7, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6,
    7, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 148,
    150, 151, 148, 150, 151, 92, 112, 144, 62, 92, 112, 144, 62, 148, 151, 92,
    112, 144, 62, 92, 112, 144, 62, 0, 1, 12, 19, 20, 21, 22, 1, 12,
    19, 20, 92, 112, 144, 62, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39,
    126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69,
    126, 69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69, 126, 69, 92, 112,
    144, 62, 125, 39, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39,
    126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69,
    126, 69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69, 126, 69, 92, 112,
    144, 62, 125, 39, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39,
    126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69,
    126, 69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 148, 150, 151, 126,
    69, 148, 150, 151, 126, 69, 148, 150, 151, 126, 69, 148, 150, 151, 126, 69,
    148, 150, 151, 126, 69, 148, 150, 151, 126, 69, 148, 150, 151, 126, 69, 148,
    150, 151, 126, 69, 148, 150, 151, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 92, 112, 144, 62, 92, 112, 144, 62, 0, 1, 12, 19, 20,
    21, 22, 23, 0, 1, 12, 19, 20, 21, 22, 23, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 92, 112, 144, 62, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 125,
    39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80,
    81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98,
    126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126,
    69, 125, 39, 53, 126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126,
    69, 126, 69, 90, 87, 122, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 0, 1, 12,
    19, 126, 69, 126, 69, 126, 69, 1, 12, 19, 1, 12, 19, 126, 69, 92,
    112, 144, 62, 126, 69, 0, 1, 12, 92, 112, 144, 62, 0, 1, 92, 112,
    144, 62, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92,
    112, 144, 62, 126, 69, 126, 69, 92, 112, 144, 62, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 125,
    39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80,
    81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98,
    126, 69, 126, 69, 92, 62, 112, 144, 134, 55, 90, 87, 122, 90, 87, 122,
    90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122,
    90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 0, 1, 12, 19, 20, 21,
    22, 23, 0, 1, 12, 19, 20, 21, 22, 23, 70, 143, 40, 92, 112, 144,
    62, 126, 69, 70, 143, 40, 92, 112, 144, 62, 126, 69, 70, 143, 40, 92,
    112, 144, 62, 126, 69, 70, 143, 40, 92, 112, 144, 62, 126, 69, 70, 143,
    40, 92, 112, 144, 62, 126, 69, 70, 143, 40, 92, 112, 144, 62, 126, 69,
    70, 143, 40, 92, 112, 144, 62, 126, 69, 70, 143, 40, 92, 112, 144, 62,
    126, 69, 70, 143, 40, 92, 112, 144, 62, 126, 69, 70, 143, 40, 92, 112,
    144, 62, 126, 69, 70, 143, 40, 92, 112, 144, 62, 126, 69, 126, 69, 0,
    1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 92,
    112, 144, 62, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24,
    25, 2, 3, 4, 5, 6, 7, 92, 112, 144, 62, 126, 69, 126, 69, 0,
    1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 92,
    112, 144, 62, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24,
    25, 2, 3, 4, 5, 6, 7, 92, 112, 144, 62, 126, 69, 126, 69, 0,
    1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 92,
    112, 144, 62, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24,
    25, 2, 3, 4, 5, 6, 7, 92, 112, 144, 62, 126, 69, 126, 69, 0,
    1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 92,
    112, 144, 62, 126, 69, 92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144,
    62, 92, 112, 144, 62, 106, 84, 102, 126, 69, 0, 1, 12, 19, 20, 21,
    22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19, 20, 21,
    22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 92, 112, 144, 62, 43, 121,
    126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3,
    4, 5, 6, 7, 126, 69, 55, 92, 112, 144, 62, 148, 150, 151, 92, 112,
    144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 126, 69, 94, 64, 28,
    31, 29, 30, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 92, 112, 144,
    62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39,
    120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81,
    97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126,
    69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112,
    144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125,
    39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80,
    81, 97, 98, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24,
    25, 2, 3, 4, 5, 6, 7, 126, 69, 92, 112, 144, 62, 125, 39, 126,
    69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98,
    126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92,
    112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 125, 39, 53, 126,
    69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 148, 150, 151, 125, 39,
    53, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69,
    90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122,
    139, 88, 139, 88, 139, 88, 139, 88, 139, 88, 139, 88, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 0, 1, 12, 19,
    20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 92, 112, 144, 62,
    92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62,
    92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62,
    92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62,
    92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62,
    125, 39, 120, 80, 81, 97, 98, 126, 69, 125, 39, 53, 126, 69, 125, 39,
    53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53,
    126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126,
    69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69,
    125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125,
    39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39,
    53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53,
    126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126,
    69, 125, 39, 53, 126, 69, 92, 112, 144, 62, 126, 69, 126, 69, 126, 69,
    92, 112, 144, 62, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 126, 69,
    126, 69, 126, 69, 92, 112, 144, 62, 126, 69, 126, 69, 126, 69, 92, 112,
    144, 62, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 126, 69, 126, 69,
    126, 69, 92, 112, 144, 62, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62,
    126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 126, 69, 126, 69, 126, 69,
    92, 112, 144, 62, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 92, 112,
    144, 62, 139, 88, 84, 102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88,
    84, 102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88, 84, 102, 126, 69,
    126, 69, 92, 112, 144, 62, 139, 88, 84, 102, 126, 69, 126, 69, 92, 112,
    144, 62, 139, 88, 84, 102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88,
    84, 102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88, 84, 102, 126, 69,
    126, 69, 92, 112, 144, 62, 139, 88, 84, 102, 126, 69, 126, 69, 92, 112,
    144, 62, 139, 88, 84, 102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88,
    84, 102, 126, 69, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 125, 39,
    53, 126, 69, 148, 150, 151, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97,
    98, 126, 69, 0, 1, 0, 1, 12, 19, 20, 139, 88, 139, 88, 0, 1,
    12, 19, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 92, 62, 112, 144,
    134, 55, 0, 1, 12, 19, 0, 1, 12, 19, 148, 150, 151, 92, 62, 112,
    144, 134, 55, 126, 69, 92, 62, 112, 144, 134, 55, 92, 62, 112, 144, 134,
    55, 92, 62, 112, 144, 134, 55, 92, 62, 112, 144, 134, 55, 92, 62, 112,
    144, 134, 55, 92, 62, 112, 144, 134, 55, 92, 62, 112, 144, 134, 55, 92,
    62, 112, 144, 134, 55, 92, 62, 112, 144, 134, 55, 92, 62, 112, 144, 134,
    55, 92, 62, 112, 144, 134, 55, 92, 62, 112, 144, 134, 55, 92, 62, 112,
    144, 134, 55, 92, 62, 112, 144, 134, 55, 92, 62, 112, 144, 134, 55, 92,
    62, 112, 144, 134, 55, 92, 62, 112, 144, 134, 55, 92, 112, 144, 62, 92,
    112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92,
    112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92,
    112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92,
    112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 92, 112, 144, 62, 125,
    39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80,
    81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98,
    126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92,
    112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62,
    125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120,
    80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97,
    98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69,
    92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144,
    62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39,
    120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81,
    97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126,
    69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112,
    144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 125, 39, 53, 126, 69,
    125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125,
    39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39,
    53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53,
    126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126,
    69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 0, 1, 12, 19, 20,
    21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13,
    14, 15, 16, 17, 18, 1, 12, 19, 20, 0, 1, 12, 0, 1, 12, 92,
    112, 144, 62, 0, 1, 12, 19, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144,
    62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92,
    112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126,
    69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62, 126, 69, 1, 12, 19,
    20, 126, 69, 126, 69, 0, 1, 90, 110, 83, 0, 1, 126, 69, 92, 112,
    144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125,
    39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80,
    81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98,
    126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92,
    112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62,
    125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120,
    80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97,
    98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69,
    92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144,
    62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39,
    120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81,
    97, 98, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39,
    53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53,
    126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126,
    69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69,
    125, 39, 53, 126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69,
    126, 69, 90, 87, 122, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 126,
    69, 92, 112, 144, 62, 92, 62, 112, 144, 134, 55, 126, 69, 92, 112, 144,
    62, 126, 69, 92, 112, 144, 62, 126, 69, 70, 143, 40, 92, 112, 144, 62,
    92, 112, 144, 62, 126, 69, 126, 69, 92, 112, 144, 62, 70, 40, 107, 54,
    92, 112, 144, 62, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 92, 112,
    144, 62, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 126, 69, 126, 69,
    126, 69, 0, 1, 12, 19, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148,
    150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 0, 1,
    12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 8, 9,
    10, 11, 13, 14, 15, 16, 17, 18, 0, 1, 12, 19, 20, 21, 22, 23,
    24, 25, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 15, 16,
    17, 18, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69,
    126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69, 126, 69,
    92, 112, 144, 62, 125, 39, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62,
    126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 126, 69, 126, 69, 126, 69,
    92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144,
    62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 70, 143, 40, 92, 112, 144,
    62, 126, 69, 70, 143, 40, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62,
    139, 88, 84, 102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88, 84, 102,
    126, 69, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3,
    4, 5, 6, 7, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25,
    2, 3, 4, 5, 6, 7, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112,
    144, 62, 126, 69, 104, 85, 46, 50, 56, 57, 58, 59, 135, 136, 137, 138,
    145, 63, 95, 114, 118, 86, 68, 26, 0, 1, 12, 19, 20, 21, 22, 23,
    24, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6,
    7, 92, 112, 144, 62, 0, 1, 12, 19, 20, 21, 92, 112, 144, 62, 0,
    1, 12, 19, 20, 21, 0, 1, 12, 19, 20, 92, 112, 144, 62, 125, 39,
    120, 80, 81, 97, 98, 126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122,
    126, 69, 126, 69, 90, 87, 122, 125, 39, 53, 126, 69, 125, 39, 53, 126,
    69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 90, 87,
    122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 92, 112,
    144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 125, 39, 53, 126, 69,
    126, 69, 70, 143, 40, 92, 112, 144, 62, 126, 69, 90, 87, 122, 90, 87,
    122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 1, 12, 19, 20, 126,
    69, 126, 69, 1, 12, 19, 20, 126, 69, 126, 69, 1, 12, 19, 20, 126,
    69, 126, 69, 1, 12, 19, 20, 126, 69, 126, 69, 1, 12, 19, 20, 126,
    69, 126, 69, 1, 12, 19, 20, 126, 69, 126, 69, 1, 12, 19, 20, 126,
    69, 126, 69, 1, 12, 19, 20, 126, 69, 126, 69, 1, 12, 19, 20, 126,
    69, 126, 69, 1, 12, 19, 20, 126, 69, 126, 69, 1, 12, 19, 20, 126,
    69, 126, 69, 1, 12, 19, 20, 126, 69, 126, 69, 1, 12, 19, 20, 126,
    69, 126, 69, 1, 12, 19, 20, 126, 69, 126, 69, 1, 12, 19, 20, 126,
    69, 126, 69, 1, 12, 19, 20, 126, 69, 126, 69, 1, 12, 19, 20, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 92, 62, 112,
    144, 134, 55, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 92, 62, 112,
    144, 134, 55, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 125, 39, 53,
    126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 90,
    87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 125,
    39, 53, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126,
    69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87,
    122, 125, 39, 53, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97,
    98, 126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69,
    90, 87, 122, 61, 146, 52, 67, 44, 125, 39, 53, 126, 69, 92, 112, 144,
    62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 90, 87, 122, 90, 87, 122,
    90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 125, 39, 53, 126, 69, 92,
    112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 90, 87, 122, 90,
    87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 125, 39, 53, 126,
    69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 90, 87,
    122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 125, 39,
    53, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69,
    90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122,
    125, 39, 53, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98,
    126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90,
    87, 122, 125, 39, 53, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81,
    97, 98, 126, 69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126,
    69, 90, 87, 122, 148, 150, 151, 125, 39, 53, 126, 69, 92, 112, 144, 62,
    125, 39, 120, 80, 81, 97, 98, 126, 69, 90, 87, 122, 90, 87, 122, 90,
    87, 122, 126, 69, 126, 69, 90, 87, 122, 125, 39, 53, 126, 69, 92, 112,
    144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 90, 87, 122, 90, 87,
    122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 125, 39, 53, 126, 69,
    92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 90, 87, 122,
    90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 0, 1, 12,
    19, 20, 21, 22, 23, 24, 25, 2, 3, 4, 5, 6, 7, 79, 27, 45,
    126, 69, 92, 112, 144, 62, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25,
    2, 3, 4, 5, 6, 7, 79, 27, 45, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112,
    144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125,
    39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80,
    81, 97, 98, 126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98,
    126, 69, 92, 112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92,
    112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 92, 112, 144, 62,
    125, 39, 120, 80, 81, 97, 98, 126, 69, 125, 39, 53, 126, 69, 125, 39,
    53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53,
    126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126, 69, 125, 39, 53, 126,
    69, 92, 112, 144, 62, 139, 88, 84, 102, 126, 69, 126, 69, 92, 112, 144,
    62, 139, 88, 84, 102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88, 84,
    102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88, 84, 102, 126, 69, 126,
    69, 92, 112, 144, 62, 139, 88, 84, 102, 126, 69, 126, 69, 92, 112, 144,
    62, 139, 88, 84, 102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88, 84,
    102, 126, 69, 126, 69, 92, 112, 144, 62, 139, 88, 84, 102, 126, 69, 126,
    69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69, 126, 69, 92, 112, 144,
    62, 125, 39, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 126,
    69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69, 126,
    69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69, 126, 69, 92, 112, 144,
    62, 125, 39, 126, 69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 126,
    69, 126, 69, 126, 69, 92, 112, 144, 62, 125, 39, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126, 69, 126,
    69, 92, 112, 144, 62, 106, 84, 102, 126, 69, 92, 112, 144, 62, 106, 84,
    102, 126, 69, 92, 112, 144, 62, 106, 84, 102, 126, 69, 92, 112, 144, 62,
    106, 84, 102, 126, 69, 92, 112, 144, 62, 106, 84, 102, 126, 69, 92, 112,
    144, 62, 106, 84, 102, 126, 69, 92, 112, 144, 62, 106, 84, 102, 126, 69,
    92, 112, 144, 62, 106, 84, 102, 126, 69, 116, 108, 103, 117, 92, 112, 144,
    62, 126, 69, 116, 108, 103, 117, 92, 112, 144, 62, 126, 69, 116, 108, 103,
    117, 92, 112, 144, 62, 126, 69, 116, 108, 103, 117, 92, 112, 144, 62, 126,
    69, 116, 108, 103, 117, 92, 112, 144, 62, 126, 69, 116, 108, 103, 117, 92,
    112, 144, 62, 126, 69, 116, 108, 103, 117, 92, 112, 144, 62, 126, 69, 116,
    108, 103, 117, 92, 112, 144, 62, 126, 69, 92, 62, 112, 144, 134, 55, 126,
    69, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 126, 69, 92, 62, 112,
    144, 134, 55, 126, 69, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 126,
    69, 92, 62, 112, 144, 134, 55, 126, 69, 126, 69, 92, 62, 112, 144, 134,
    55, 126, 69, 126, 69, 92, 62, 112, 144, 134, 55, 126, 69, 126, 69, 92,
    62, 112, 144, 134, 55, 126, 69, 126, 69, 126, 69, 124, 123, 73, 89, 34,
    134, 55, 126, 69, 124, 123, 73, 89, 34, 134, 55, 126, 69, 124, 123, 73,
    89, 34, 134, 55, 126, 69, 0, 1, 12, 19, 20, 21, 22, 23, 24, 25,
    2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 14, 15, 16, 17, 18,
    126, 69, 126, 69, 92, 112, 144, 62, 1, 12, 19, 20, 92, 112, 144, 62,
    1, 12, 19, 20, 92, 112, 144, 62, 1, 12, 19, 20, 92, 112, 144, 62,
    90, 133, 99, 74, 126, 69, 92, 112, 144, 62, 126, 69, 92, 112, 144, 62,
    139, 88, 126, 69, 126, 69, 148, 150, 151, 92, 112, 144, 62, 125, 39, 120,
    80, 81, 97, 98, 126, 69, 125, 39, 53, 126, 69, 90, 87, 122, 90, 87,
    122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 92, 112, 144, 62, 125,
    39, 120, 80, 81, 97, 98, 126, 69, 125, 39, 53, 126, 69, 90, 87, 122,
    90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 92, 112, 144,
    62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 125, 39, 53, 126, 69, 90,
    87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87, 122, 92,
    112, 144, 62, 125, 39, 120, 80, 81, 97, 98, 126, 69, 125, 39, 53, 126,
    69, 90, 87, 122, 90, 87, 122, 90, 87, 122, 126, 69, 126, 69, 90, 87,
    122, 148, 150, 151, 148, 150, 151, 148, 150, 151, 148, 150, 151, 126, 69, 92,
    112, 144, 62, 126, 69, 126, 69, 56, 57, 58, 59, 135, 136, 137, 138, 145,
    63, 95, 114, 126, 69, 126, 69, 79, 141, 27, 142, 66, 45, 92, 112, 144,
    62, 126, 69, 79, 27, 132, 65, 126, 69, 126, 69, 90, 87, 122, 90, 87,
    122, 90, 87, 122, 90, 87, 122, 126, 69,
];

const fn prop_accepts(kind: BlockKind, prop: Prop, value: Value) -> bool {
    let s = &BLOCK_SCHEMAS[kind as usize];
    let mut i = 0usize;
    while i < s.props_len as usize {
        let ps = &PROP_SCHEMAS[s.props_offset as usize + i];
        if ps.prop == prop as u8 {
            let mut j = 0usize;
            while j < ps.values_len as usize {
                if PROP_VALUES[ps.values_offset as usize + j] == value as u8 { return true; }
                j += 1;
            }
            return false;
        }
        i += 1;
    }
    false
}

/// View over a generated state struct or raw `BlockState`.
pub trait StateView {
    fn state_id(&self) -> u32;
    fn kind(&self) -> BlockKind { kind_of(self.state_id()) }
}

/// Raw 26.4.1 block state ID (`0..37840`), with O(1) const property transitions.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct BlockState(pub u32);

impl BlockState {
    pub const AIR: Self = Self(0);
    pub const fn from_id(id: u32) -> Self { Self(id) }
    pub const fn to_id(self) -> u32 { self.0 }
    pub const fn kind(self) -> BlockKind { kind_of(self.0) }
    pub const fn get(self, prop: Prop) -> Option<Value> {
        let s = &BLOCK_SCHEMAS[kind_of(self.0) as usize];
        if self.0 < s.base || self.0 >= s.base + s.count as u32 { return None; }
        let mut i = 0usize;
        while i < s.props_len as usize {
            let ps = &PROP_SCHEMAS[s.props_offset as usize + i];
            if ps.prop == prop as u8 {
                let n = ps.values_len as usize;
                let local = (self.0 - s.base) / ps.stride as u32;
                let idx = (local % n as u32) as usize;
                return value_from_u8(PROP_VALUES[ps.values_offset as usize + idx]);
            }
            i += 1;
        }
        None
    }
    pub const fn has(self, prop: Prop) -> bool { self.get(prop).is_some() }
    pub const fn with(self, prop: Prop, value: Value) -> Self {
        let s = &BLOCK_SCHEMAS[kind_of(self.0) as usize];
        if self.0 < s.base || self.0 >= s.base + s.count as u32 { return self; }
        let mut i = 0usize;
        while i < s.props_len as usize {
            let ps = &PROP_SCHEMAS[s.props_offset as usize + i];
            if ps.prop == prop as u8 {
                let n = ps.values_len as usize;
                let off = ps.values_offset as usize;
                let mut nv = n;
                let mut j = 0usize;
                while j < n {
                    if PROP_VALUES[off + j] == value as u8 { nv = j; break; }
                    j += 1;
                }
                if nv == n { return self; }
                let old = ((self.0 - s.base) / ps.stride as u32 % n as u32) as usize;
                let new_id = (self.0 as i64 + (nv as i64 - old as i64) * ps.stride as i64) as u32;
                return Self(new_id);
            }
            i += 1;
        }
        self
    }
    pub const fn is_waterlogged(self) -> bool {
        matches!(self.get(Prop::Waterlogged), Some(Value::True))
    }
    /// Vanilla derived facts for this state (O(1) const lookup).
    pub const fn meta(self) -> super::meta::BlockMeta { super::meta::meta(self.0) }
    pub const fn has_collision(self) -> bool { self.meta().has_collision }
    pub const fn is_opaque_full_cube(self) -> bool { self.meta().is_opaque_full_cube() }
    pub const fn is_redstone_conductor(self) -> bool { self.meta().redstone_conductor }
    pub const fn block_entity_kind(self) -> Option<super::meta::BlockEntityKind> {
        self.meta().block_entity
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        self.with(Prop::Facing, v.to_value())
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        self.with(Prop::Waterlogged, bool_to_value(v))
    }
    pub const fn with_north(self, v: Value) -> Self {
        self.with(Prop::North, v)
    }
    pub const fn with_east(self, v: Value) -> Self {
        self.with(Prop::East, v)
    }
    pub const fn with_south(self, v: Value) -> Self {
        self.with(Prop::South, v)
    }
    pub const fn with_west(self, v: Value) -> Self {
        self.with(Prop::West, v)
    }
    pub const fn with_power(self, v: u8) -> Self {
        self.with(Prop::Power, int_to_value(v))
    }
    pub const fn with_lit(self, v: bool) -> Self {
        self.with(Prop::Lit, bool_to_value(v))
    }
    pub const fn with_open(self, v: bool) -> Self {
        self.with(Prop::Open, bool_to_value(v))
    }
    pub const fn with_powered(self, v: bool) -> Self {
        self.with(Prop::Powered, bool_to_value(v))
    }
    pub const fn with_half(self, v: Half) -> Self {
        self.with(Prop::Half, v.to_value())
    }
    pub const fn with_hinge(self, v: Hinge) -> Self {
        self.with(Prop::Hinge, v.to_value())
    }
    pub const fn with_delay(self, v: Delay) -> Self {
        self.with(Prop::Delay, v.to_value())
    }
    pub const fn with_face(self, v: Face) -> Self {
        self.with(Prop::Face, v.to_value())
    }
    pub const fn with_shape(self, v: StairShape) -> Self {
        self.with(Prop::Shape, v.to_value())
    }
    pub const fn with_type_(self, v: SlabType) -> Self {
        self.with(Prop::Type, v.to_value())
    }
    pub const fn with_up(self, v: bool) -> Self {
        self.with(Prop::Up, bool_to_value(v))
    }
    pub const fn with_in_wall(self, v: bool) -> Self {
        self.with(Prop::InWall, bool_to_value(v))
    }
    pub const fn with_mode(self, v: ComparatorMode) -> Self {
        self.with(Prop::Mode, v.to_value())
    }
    pub const fn with_wire_north(self, v: WireSide) -> Self {
        self.with(Prop::North, v.to_value())
    }
    pub const fn with_wire_east(self, v: WireSide) -> Self {
        self.with(Prop::East, v.to_value())
    }
    pub const fn with_wire_south(self, v: WireSide) -> Self {
        self.with(Prop::South, v.to_value())
    }
    pub const fn with_wire_west(self, v: WireSide) -> Self {
        self.with(Prop::West, v.to_value())
    }
    pub const fn with_wall_north(self, v: WallConnection) -> Self {
        self.with(Prop::North, v.to_value())
    }
    pub const fn with_wall_east(self, v: WallConnection) -> Self {
        self.with(Prop::East, v.to_value())
    }
    pub const fn with_wall_south(self, v: WallConnection) -> Self {
        self.with(Prop::South, v.to_value())
    }
    pub const fn with_wall_west(self, v: WallConnection) -> Self {
        self.with(Prop::West, v.to_value())
    }
    pub const fn with_bool_north(self, v: bool) -> Self {
        self.with(Prop::North, bool_to_value(v))
    }
    pub const fn with_bool_east(self, v: bool) -> Self {
        self.with(Prop::East, bool_to_value(v))
    }
    pub const fn with_bool_south(self, v: bool) -> Self {
        self.with(Prop::South, bool_to_value(v))
    }
    pub const fn with_bool_west(self, v: bool) -> Self {
        self.with(Prop::West, bool_to_value(v))
    }
}

impl StateView for BlockState {
    fn state_id(&self) -> u32 { self.0 }
}

/// Strongly typed state for property set `{age, berries}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeBerriesState {
    pub(crate) base_state: u32,
    pub age: u8,
    pub berries: bool,
}
impl AgeBerriesState {
    pub const BASE_STATE: u32 = 35723;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            berries: matches!(s.get(Prop::Berries), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        let s = s.with(Prop::Berries, bool_to_value(self.berries));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
    pub const fn with_berries(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Berries, bool_to_value(v)) { return self; }
        Self { berries: v, ..self }
    }
}
impl StateView for AgeBerriesState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age, east, north, south, up, west}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeEastNorthSouthUpWestState {
    pub(crate) base_state: u32,
    pub age: u8,
    pub east: bool,
    pub north: bool,
    pub south: bool,
    pub up: bool,
    pub west: bool,
}
impl AgeEastNorthSouthUpWestState {
    pub const BASE_STATE: u32 = 4931;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            east: matches!(s.get(Prop::East), Some(Value::True)),
            north: matches!(s.get(Prop::North), Some(Value::True)),
            south: matches!(s.get(Prop::South), Some(Value::True)),
            up: matches!(s.get(Prop::Up), Some(Value::True)),
            west: matches!(s.get(Prop::West), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        let s = s.with(Prop::East, bool_to_value(self.east));
        let s = s.with(Prop::North, bool_to_value(self.north));
        let s = s.with(Prop::South, bool_to_value(self.south));
        let s = s.with(Prop::Up, bool_to_value(self.up));
        let s = s.with(Prop::West, bool_to_value(self.west));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
    pub const fn with_east(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::East, bool_to_value(v)) { return self; }
        Self { east: v, ..self }
    }
    pub const fn with_north(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::North, bool_to_value(v)) { return self; }
        Self { north: v, ..self }
    }
    pub const fn with_south(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::South, bool_to_value(v)) { return self; }
        Self { south: v, ..self }
    }
    pub const fn with_up(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Up, bool_to_value(v)) { return self; }
        Self { up: v, ..self }
    }
    pub const fn with_west(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::West, bool_to_value(v)) { return self; }
        Self { west: v, ..self }
    }
}
impl StateView for AgeEastNorthSouthUpWestState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age, facing}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeFacingState {
    pub(crate) base_state: u32,
    pub age: u8,
    pub facing: Facing,
}
impl AgeFacingState {
    pub const BASE_STATE: u32 = 11628;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        let s = s.with(Prop::Facing, self.facing.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
}
impl StateView for AgeFacingState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age, facing}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeFacingState56 {
    pub(crate) base_state: u32,
    pub age: u8,
    pub facing: Facing,
}
impl AgeFacingState56 {
    pub const BASE_STATE: u32 = 11640;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        let s = s.with(Prop::Facing, self.facing.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
}
impl StateView for AgeFacingState56 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age, half}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeHalfState {
    pub(crate) base_state: u32,
    pub age: u8,
    pub half: Half,
}
impl AgeHalfState {
    pub const BASE_STATE: u32 = 17605;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            half: match s.get(Prop::Half) { Some(v) => match Half::from_value(v) { Some(x) => x, None => Half::Upper }, None => Half::Upper },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        let s = s.with(Prop::Half, self.half.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
    pub const fn with_half(self, v: Half) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Half, v.to_value()) { return self; }
        Self { half: v, ..self }
    }
}
impl StateView for AgeHalfState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age, hanging, stage, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeHangingStageWaterloggedState {
    pub(crate) base_state: u32,
    pub age: u8,
    pub hanging: bool,
    pub stage: u8,
    pub waterlogged: bool,
}
impl AgeHangingStageWaterloggedState {
    pub const BASE_STATE: u32 = 46;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            hanging: matches!(s.get(Prop::Hanging), Some(Value::True)),
            stage: match s.get(Prop::Stage) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        let s = s.with(Prop::Hanging, bool_to_value(self.hanging));
        let s = s.with(Prop::Stage, int_to_value(self.stage));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
    pub const fn with_hanging(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Hanging, bool_to_value(v)) { return self; }
        Self { hanging: v, ..self }
    }
    pub const fn with_stage(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Stage, int_to_value(v)) { return self; }
        Self { stage: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for AgeHangingStageWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age, leaves, stage}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeLeavesStageState {
    pub(crate) base_state: u32,
    pub age: u8,
    pub leaves: Value,
    pub stage: u8,
}
impl AgeLeavesStageState {
    pub const BASE_STATE: u32 = 19465;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            leaves: match s.get(Prop::Leaves) { Some(v) => v, None => Value::False },
            stage: match s.get(Prop::Stage) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        let s = s.with(Prop::Leaves, self.leaves);
        let s = s.with(Prop::Stage, int_to_value(self.stage));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
    pub const fn with_leaves(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Leaves, v) { return self; }
        Self { leaves: v, ..self }
    }
    pub const fn with_stage(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Stage, int_to_value(v)) { return self; }
        Self { stage: v, ..self }
    }
}
impl StateView for AgeLeavesStageState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeState {
    pub(crate) base_state: u32,
    pub age: u8,
}
impl AgeState {
    pub const BASE_STATE: u32 = 6867;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
}
impl StateView for AgeState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeState39 {
    pub(crate) base_state: u32,
    pub age: u8,
}
impl AgeState39 {
    pub const BASE_STATE: u32 = 9010;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
}
impl StateView for AgeState39 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeState51 {
    pub(crate) base_state: u32,
    pub age: u8,
}
impl AgeState51 {
    pub const BASE_STATE: u32 = 11594;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
}
impl StateView for AgeState51 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeState69 {
    pub(crate) base_state: u32,
    pub age: u8,
}
impl AgeState69 {
    pub const BASE_STATE: u32 = 17506;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
}
impl StateView for AgeState69 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeState70 {
    pub(crate) base_state: u32,
    pub age: u8,
}
impl AgeState70 {
    pub const BASE_STATE: u32 = 17603;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
}
impl StateView for AgeState70 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{age}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AgeState73 {
    pub(crate) base_state: u32,
    pub age: u8,
}
impl AgeState73 {
    pub const BASE_STATE: u32 = 19248;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            age: match s.get(Prop::Age) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Age, int_to_value(self.age));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_age(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Age, int_to_value(v)) { return self; }
        Self { age: v, ..self }
    }
}
impl StateView for AgeState73 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{attached, disarmed, east, north, powered, south, west}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AttachedDisarmedEastNorthPoweredSouthWestState {
    pub(crate) base_state: u32,
    pub attached: bool,
    pub disarmed: bool,
    pub east: bool,
    pub north: bool,
    pub powered: bool,
    pub south: bool,
    pub west: bool,
}
impl AttachedDisarmedEastNorthPoweredSouthWestState {
    pub const BASE_STATE: u32 = 11754;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            attached: matches!(s.get(Prop::Attached), Some(Value::True)),
            disarmed: matches!(s.get(Prop::Disarmed), Some(Value::True)),
            east: matches!(s.get(Prop::East), Some(Value::True)),
            north: matches!(s.get(Prop::North), Some(Value::True)),
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
            south: matches!(s.get(Prop::South), Some(Value::True)),
            west: matches!(s.get(Prop::West), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Attached, bool_to_value(self.attached));
        let s = s.with(Prop::Disarmed, bool_to_value(self.disarmed));
        let s = s.with(Prop::East, bool_to_value(self.east));
        let s = s.with(Prop::North, bool_to_value(self.north));
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        let s = s.with(Prop::South, bool_to_value(self.south));
        let s = s.with(Prop::West, bool_to_value(self.west));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_attached(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Attached, bool_to_value(v)) { return self; }
        Self { attached: v, ..self }
    }
    pub const fn with_disarmed(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Disarmed, bool_to_value(v)) { return self; }
        Self { disarmed: v, ..self }
    }
    pub const fn with_east(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::East, bool_to_value(v)) { return self; }
        Self { east: v, ..self }
    }
    pub const fn with_north(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::North, bool_to_value(v)) { return self; }
        Self { north: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
    pub const fn with_south(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::South, bool_to_value(v)) { return self; }
        Self { south: v, ..self }
    }
    pub const fn with_west(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::West, bool_to_value(v)) { return self; }
        Self { west: v, ..self }
    }
}
impl StateView for AttachedDisarmedEastNorthPoweredSouthWestState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{attached, facing, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AttachedFacingPoweredState {
    pub(crate) base_state: u32,
    pub attached: bool,
    pub facing: Facing,
    pub powered: bool,
}
impl AttachedFacingPoweredState {
    pub const BASE_STATE: u32 = 11738;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            attached: matches!(s.get(Prop::Attached), Some(Value::True)),
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Attached, bool_to_value(self.attached));
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_attached(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Attached, bool_to_value(v)) { return self; }
        Self { attached: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for AttachedFacingPoweredState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{attached, rotation, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AttachedRotationWaterloggedState {
    pub(crate) base_state: u32,
    pub attached: bool,
    pub rotation: u8,
    pub waterlogged: bool,
}
impl AttachedRotationWaterloggedState {
    pub const BASE_STATE: u32 = 7503;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            attached: matches!(s.get(Prop::Attached), Some(Value::True)),
            rotation: match s.get(Prop::Rotation) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Attached, bool_to_value(self.attached));
        let s = s.with(Prop::Rotation, int_to_value(self.rotation));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_attached(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Attached, bool_to_value(v)) { return self; }
        Self { attached: v, ..self }
    }
    pub const fn with_rotation(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Rotation, int_to_value(v)) { return self; }
        Self { rotation: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for AttachedRotationWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{attached, thickness, vertical_direction, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AttachedThicknessVerticalDirectionWaterloggedState {
    pub(crate) base_state: u32,
    pub attached: bool,
    pub thickness: Value,
    pub vertical_direction: VerticalDirection,
    pub waterlogged: bool,
}
impl AttachedThicknessVerticalDirectionWaterloggedState {
    pub const BASE_STATE: u32 = 35643;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            attached: matches!(s.get(Prop::Attached), Some(Value::True)),
            thickness: match s.get(Prop::Thickness) { Some(v) => v, None => Value::False },
            vertical_direction: match s.get(Prop::VerticalDirection) { Some(v) => match VerticalDirection::from_value(v) { Some(x) => x, None => VerticalDirection::Up }, None => VerticalDirection::Up },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Attached, bool_to_value(self.attached));
        let s = s.with(Prop::Thickness, self.thickness);
        let s = s.with(Prop::VerticalDirection, self.vertical_direction.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_attached(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Attached, bool_to_value(v)) { return self; }
        Self { attached: v, ..self }
    }
    pub const fn with_thickness(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Thickness, v) { return self; }
        Self { thickness: v, ..self }
    }
    pub const fn with_vertical_direction(self, v: VerticalDirection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::VerticalDirection, v.to_value()) { return self; }
        Self { vertical_direction: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for AttachedThicknessVerticalDirectionWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{attachment, facing, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AttachmentFacingPoweredState {
    pub(crate) base_state: u32,
    pub attachment: Attachment,
    pub facing: Facing,
    pub powered: bool,
}
impl AttachmentFacingPoweredState {
    pub const BASE_STATE: u32 = 24991;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            attachment: match s.get(Prop::Attachment) { Some(v) => match Attachment::from_value(v) { Some(x) => x, None => Attachment::Floor }, None => Attachment::Floor },
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Attachment, self.attachment.to_value());
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_attachment(self, v: Attachment) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Attachment, v.to_value()) { return self; }
        Self { attachment: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for AttachmentFacingPoweredState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{axis, creaking_heart_state, natural}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AxisCreakingHeartStateNaturalState {
    pub(crate) base_state: u32,
    pub axis: Axis,
    pub creaking_heart_state: Value,
    pub natural: bool,
}
impl AxisCreakingHeartStateNaturalState {
    pub const BASE_STATE: u32 = 5445;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            axis: match s.get(Prop::Axis) { Some(v) => match Axis::from_value(v) { Some(x) => x, None => Axis::X }, None => Axis::X },
            creaking_heart_state: match s.get(Prop::CreakingHeartState) { Some(v) => v, None => Value::False },
            natural: matches!(s.get(Prop::Natural), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Axis, self.axis.to_value());
        let s = s.with(Prop::CreakingHeartState, self.creaking_heart_state);
        let s = s.with(Prop::Natural, bool_to_value(self.natural));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_axis(self, v: Axis) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Axis, v.to_value()) { return self; }
        Self { axis: v, ..self }
    }
    pub const fn with_creaking_heart_state(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::CreakingHeartState, v) { return self; }
        Self { creaking_heart_state: v, ..self }
    }
    pub const fn with_natural(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Natural, bool_to_value(v)) { return self; }
        Self { natural: v, ..self }
    }
}
impl StateView for AxisCreakingHeartStateNaturalState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{axis}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AxisState {
    pub(crate) base_state: u32,
    pub axis: Axis,
}
impl AxisState {
    pub const BASE_STATE: u32 = 22;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            axis: match s.get(Prop::Axis) { Some(v) => match Axis::from_value(v) { Some(x) => x, None => Axis::X }, None => Axis::X },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Axis, self.axis.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_axis(self, v: Axis) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Axis, v.to_value()) { return self; }
        Self { axis: v, ..self }
    }
}
impl StateView for AxisState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{axis}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AxisState42 {
    pub(crate) base_state: u32,
    pub axis: Axis,
}
impl AxisState42 {
    pub const BASE_STATE: u32 = 9100;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            axis: match s.get(Prop::Axis) { Some(v) => match Axis::from_value(v) { Some(x) => x, None => Axis::X }, None => Axis::X },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Axis, self.axis.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_axis(self, v: Axis) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Axis, v.to_value()) { return self; }
        Self { axis: v, ..self }
    }
}
impl StateView for AxisState42 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{axis, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AxisWaterloggedState {
    pub(crate) base_state: u32,
    pub axis: Axis,
    pub waterlogged: bool,
}
impl AxisWaterloggedState {
    pub const BASE_STATE: u32 = 10393;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            axis: match s.get(Prop::Axis) { Some(v) => match Axis::from_value(v) { Some(x) => x, None => Axis::X }, None => Axis::X },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Axis, self.axis.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_axis(self, v: Axis) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Axis, v.to_value()) { return self; }
        Self { axis: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for AxisWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{berries}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BerriesState {
    pub(crate) base_state: u32,
    pub berries: bool,
}
impl BerriesState {
    pub const BASE_STATE: u32 = 35775;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            berries: matches!(s.get(Prop::Berries), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Berries, bool_to_value(self.berries));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_berries(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Berries, bool_to_value(v)) { return self; }
        Self { berries: v, ..self }
    }
}
impl StateView for BerriesState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{bites}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BitesState {
    pub(crate) base_state: u32,
    pub bites: u8,
}
impl BitesState {
    pub const BASE_STATE: u32 = 9110;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            bites: match s.get(Prop::Bites) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Bites, int_to_value(self.bites));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_bites(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Bites, int_to_value(v)) { return self; }
        Self { bites: v, ..self }
    }
}
impl StateView for BitesState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{bloom}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BloomState {
    pub(crate) base_state: u32,
    pub bloom: bool,
}
impl BloomState {
    pub const BASE_STATE: u32 = 33205;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            bloom: matches!(s.get(Prop::Bloom), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Bloom, bool_to_value(self.bloom));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_bloom(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Bloom, bool_to_value(v)) { return self; }
        Self { bloom: v, ..self }
    }
}
impl StateView for BloomState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{bottom, distance, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BottomDistanceWaterloggedState {
    pub(crate) base_state: u32,
    pub bottom: bool,
    pub distance: u8,
    pub waterlogged: bool,
}
impl BottomDistanceWaterloggedState {
    pub const BASE_STATE: u32 = 24892;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            bottom: matches!(s.get(Prop::Bottom), Some(Value::True)),
            distance: match s.get(Prop::Distance) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Bottom, bool_to_value(self.bottom));
        let s = s.with(Prop::Distance, int_to_value(self.distance));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_bottom(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Bottom, bool_to_value(v)) { return self; }
        Self { bottom: v, ..self }
    }
    pub const fn with_distance(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Distance, int_to_value(v)) { return self; }
        Self { distance: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for BottomDistanceWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{bottom, east, north, south, west}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct BottomEastNorthSouthWestState {
    pub(crate) base_state: u32,
    pub bottom: bool,
    pub east: WallConnection,
    pub north: WallConnection,
    pub south: WallConnection,
    pub west: WallConnection,
}
impl BottomEastNorthSouthWestState {
    pub const BASE_STATE: u32 = 37671;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            bottom: matches!(s.get(Prop::Bottom), Some(Value::True)),
            east: match s.get(Prop::East) { Some(v) => match WallConnection::from_value(v) { Some(x) => x, None => WallConnection::None }, None => WallConnection::None },
            north: match s.get(Prop::North) { Some(v) => match WallConnection::from_value(v) { Some(x) => x, None => WallConnection::None }, None => WallConnection::None },
            south: match s.get(Prop::South) { Some(v) => match WallConnection::from_value(v) { Some(x) => x, None => WallConnection::None }, None => WallConnection::None },
            west: match s.get(Prop::West) { Some(v) => match WallConnection::from_value(v) { Some(x) => x, None => WallConnection::None }, None => WallConnection::None },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Bottom, bool_to_value(self.bottom));
        let s = s.with(Prop::East, self.east.to_value());
        let s = s.with(Prop::North, self.north.to_value());
        let s = s.with(Prop::South, self.south.to_value());
        let s = s.with(Prop::West, self.west.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_bottom(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Bottom, bool_to_value(v)) { return self; }
        Self { bottom: v, ..self }
    }
    pub const fn with_east(self, v: WallConnection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::East, v.to_value()) { return self; }
        Self { east: v, ..self }
    }
    pub const fn with_north(self, v: WallConnection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::North, v.to_value()) { return self; }
        Self { north: v, ..self }
    }
    pub const fn with_south(self, v: WallConnection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::South, v.to_value()) { return self; }
        Self { south: v, ..self }
    }
    pub const fn with_west(self, v: WallConnection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::West, v.to_value()) { return self; }
        Self { west: v, ..self }
    }
}
impl StateView for BottomEastNorthSouthWestState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{can_summon, shrieking, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CanSummonShriekingWaterloggedState {
    pub(crate) base_state: u32,
    pub can_summon: bool,
    pub shrieking: bool,
    pub waterlogged: bool,
}
impl CanSummonShriekingWaterloggedState {
    pub const BASE_STATE: u32 = 33207;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            can_summon: matches!(s.get(Prop::CanSummon), Some(Value::True)),
            shrieking: matches!(s.get(Prop::Shrieking), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::CanSummon, bool_to_value(self.can_summon));
        let s = s.with(Prop::Shrieking, bool_to_value(self.shrieking));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_can_summon(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::CanSummon, bool_to_value(v)) { return self; }
        Self { can_summon: v, ..self }
    }
    pub const fn with_shrieking(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Shrieking, bool_to_value(v)) { return self; }
        Self { shrieking: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for CanSummonShriekingWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{candles, lit, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CandleState {
    pub(crate) base_state: u32,
    pub candles: u8,
    pub lit: bool,
    pub waterlogged: bool,
}
impl CandleState {
    pub const BASE_STATE: u32 = 27282;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            candles: match s.get(Prop::Candles) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            lit: matches!(s.get(Prop::Lit), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Candles, int_to_value(self.candles));
        let s = s.with(Prop::Lit, bool_to_value(self.lit));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_candles(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Candles, int_to_value(v)) { return self; }
        Self { candles: v, ..self }
    }
    pub const fn with_lit(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Lit, bool_to_value(v)) { return self; }
        Self { lit: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for CandleState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{charges}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChargesState {
    pub(crate) base_state: u32,
    pub charges: u8,
}
impl ChargesState {
    pub const BASE_STATE: u32 = 26007;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            charges: match s.get(Prop::Charges) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Charges, int_to_value(self.charges));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_charges(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Charges, int_to_value(v)) { return self; }
        Self { charges: v, ..self }
    }
}
impl StateView for ChargesState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, mode, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ComparatorState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub mode: ComparatorMode,
    pub powered: bool,
}
impl ComparatorState {
    pub const BASE_STATE: u32 = 13443;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            mode: match s.get(Prop::Mode) { Some(v) => match ComparatorMode::from_value(v) { Some(x) => x, None => ComparatorMode::Compare }, None => ComparatorMode::Compare },
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Mode, self.mode.to_value());
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_mode(self, v: ComparatorMode) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Mode, v.to_value()) { return self; }
        Self { mode: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for ComparatorState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{conditional, facing}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConditionalFacingState {
    pub(crate) base_state: u32,
    pub conditional: bool,
    pub facing: Facing,
}
impl ConditionalFacingState {
    pub const BASE_STATE: u32 = 12123;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            conditional: matches!(s.get(Prop::Conditional), Some(Value::True)),
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Conditional, bool_to_value(self.conditional));
        let s = s.with(Prop::Facing, self.facing.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_conditional(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Conditional, bool_to_value(v)) { return self; }
        Self { conditional: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
}
impl StateView for ConditionalFacingState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{copper_golem_pose, facing, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CopperGolemPoseFacingWaterloggedState {
    pub(crate) base_state: u32,
    pub copper_golem_pose: Value,
    pub facing: Facing,
    pub waterlogged: bool,
}
impl CopperGolemPoseFacingWaterloggedState {
    pub const BASE_STATE: u32 = 35194;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            copper_golem_pose: match s.get(Prop::CopperGolemPose) { Some(v) => v, None => Value::False },
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::CopperGolemPose, self.copper_golem_pose);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_copper_golem_pose(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::CopperGolemPose, v) { return self; }
        Self { copper_golem_pose: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for CopperGolemPoseFacingWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, powered, side_chain, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CopperGrateState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub powered: bool,
    pub side_chain: Value,
    pub waterlogged: bool,
}
impl CopperGrateState {
    pub const BASE_STATE: u32 = 4092;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
            side_chain: match s.get(Prop::SideChain) { Some(v) => v, None => Value::False },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        let s = s.with(Prop::SideChain, self.side_chain);
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
    pub const fn with_side_chain(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::SideChain, v) { return self; }
        Self { side_chain: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for CopperGrateState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{cracked, facing, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CrackedFacingWaterloggedState {
    pub(crate) base_state: u32,
    pub cracked: bool,
    pub facing: Facing,
    pub waterlogged: bool,
}
impl CrackedFacingWaterloggedState {
    pub const BASE_STATE: u32 = 37560;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            cracked: matches!(s.get(Prop::Cracked), Some(Value::True)),
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Cracked, bool_to_value(self.cracked));
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_cracked(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Cracked, bool_to_value(v)) { return self; }
        Self { cracked: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for CrackedFacingWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{crafting, orientation, triggered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CraftingOrientationTriggeredState {
    pub(crate) base_state: u32,
    pub crafting: bool,
    pub orientation: Orientation,
    pub triggered: bool,
}
impl CraftingOrientationTriggeredState {
    pub const BASE_STATE: u32 = 37576;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            crafting: matches!(s.get(Prop::Crafting), Some(Value::True)),
            orientation: match s.get(Prop::Orientation) { Some(v) => match Orientation::from_value(v) { Some(x) => x, None => Orientation::DownEast }, None => Orientation::DownEast },
            triggered: matches!(s.get(Prop::Triggered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Crafting, bool_to_value(self.crafting));
        let s = s.with(Prop::Orientation, self.orientation.to_value());
        let s = s.with(Prop::Triggered, bool_to_value(self.triggered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_crafting(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Crafting, bool_to_value(v)) { return self; }
        Self { crafting: v, ..self }
    }
    pub const fn with_orientation(self, v: Orientation) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Orientation, v.to_value()) { return self; }
        Self { orientation: v, ..self }
    }
    pub const fn with_triggered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Triggered, bool_to_value(v)) { return self; }
        Self { triggered: v, ..self }
    }
}
impl StateView for CraftingOrientationTriggeredState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, half, hinge, open, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DoorState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub half: Half,
    pub hinge: Hinge,
    pub open: bool,
    pub powered: bool,
}
impl DoorState {
    pub const BASE_STATE: u32 = 7243;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            half: match s.get(Prop::Half) { Some(v) => match Half::from_value(v) { Some(x) => x, None => Half::Upper }, None => Half::Upper },
            hinge: match s.get(Prop::Hinge) { Some(v) => match Hinge::from_value(v) { Some(x) => x, None => Hinge::Left }, None => Hinge::Left },
            open: matches!(s.get(Prop::Open), Some(Value::True)),
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Half, self.half.to_value());
        let s = s.with(Prop::Hinge, self.hinge.to_value());
        let s = s.with(Prop::Open, bool_to_value(self.open));
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_half(self, v: Half) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Half, v.to_value()) { return self; }
        Self { half: v, ..self }
    }
    pub const fn with_hinge(self, v: Hinge) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Hinge, v.to_value()) { return self; }
        Self { hinge: v, ..self }
    }
    pub const fn with_open(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Open, bool_to_value(v)) { return self; }
        Self { open: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for DoorState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{down, east, north, south, up, waterlogged, west}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DownEastNorthSouthUpWaterloggedWestState {
    pub(crate) base_state: u32,
    pub down: bool,
    pub east: bool,
    pub north: bool,
    pub south: bool,
    pub up: bool,
    pub waterlogged: bool,
    pub west: bool,
}
impl DownEastNorthSouthUpWaterloggedWestState {
    pub const BASE_STATE: u32 = 10537;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            down: matches!(s.get(Prop::Down), Some(Value::True)),
            east: matches!(s.get(Prop::East), Some(Value::True)),
            north: matches!(s.get(Prop::North), Some(Value::True)),
            south: matches!(s.get(Prop::South), Some(Value::True)),
            up: matches!(s.get(Prop::Up), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
            west: matches!(s.get(Prop::West), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Down, bool_to_value(self.down));
        let s = s.with(Prop::East, bool_to_value(self.east));
        let s = s.with(Prop::North, bool_to_value(self.north));
        let s = s.with(Prop::South, bool_to_value(self.south));
        let s = s.with(Prop::Up, bool_to_value(self.up));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        let s = s.with(Prop::West, bool_to_value(self.west));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_down(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Down, bool_to_value(v)) { return self; }
        Self { down: v, ..self }
    }
    pub const fn with_east(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::East, bool_to_value(v)) { return self; }
        Self { east: v, ..self }
    }
    pub const fn with_north(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::North, bool_to_value(v)) { return self; }
        Self { north: v, ..self }
    }
    pub const fn with_south(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::South, bool_to_value(v)) { return self; }
        Self { south: v, ..self }
    }
    pub const fn with_up(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Up, bool_to_value(v)) { return self; }
        Self { up: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
    pub const fn with_west(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::West, bool_to_value(v)) { return self; }
        Self { west: v, ..self }
    }
}
impl StateView for DownEastNorthSouthUpWaterloggedWestState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{down, east, north, south, up, west}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DownEastNorthSouthUpWestState {
    pub(crate) base_state: u32,
    pub down: bool,
    pub east: bool,
    pub north: bool,
    pub south: bool,
    pub up: bool,
    pub west: bool,
}
impl DownEastNorthSouthUpWestState {
    pub const BASE_STATE: u32 = 9913;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            down: matches!(s.get(Prop::Down), Some(Value::True)),
            east: matches!(s.get(Prop::East), Some(Value::True)),
            north: matches!(s.get(Prop::North), Some(Value::True)),
            south: matches!(s.get(Prop::South), Some(Value::True)),
            up: matches!(s.get(Prop::Up), Some(Value::True)),
            west: matches!(s.get(Prop::West), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Down, bool_to_value(self.down));
        let s = s.with(Prop::East, bool_to_value(self.east));
        let s = s.with(Prop::North, bool_to_value(self.north));
        let s = s.with(Prop::South, bool_to_value(self.south));
        let s = s.with(Prop::Up, bool_to_value(self.up));
        let s = s.with(Prop::West, bool_to_value(self.west));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_down(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Down, bool_to_value(v)) { return self; }
        Self { down: v, ..self }
    }
    pub const fn with_east(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::East, bool_to_value(v)) { return self; }
        Self { east: v, ..self }
    }
    pub const fn with_north(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::North, bool_to_value(v)) { return self; }
        Self { north: v, ..self }
    }
    pub const fn with_south(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::South, bool_to_value(v)) { return self; }
        Self { south: v, ..self }
    }
    pub const fn with_up(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Up, bool_to_value(v)) { return self; }
        Self { up: v, ..self }
    }
    pub const fn with_west(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::West, bool_to_value(v)) { return self; }
        Self { west: v, ..self }
    }
}
impl StateView for DownEastNorthSouthUpWestState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{drag}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DragState {
    pub(crate) base_state: u32,
    pub drag: bool,
}
impl DragState {
    pub const BASE_STATE: u32 = 19480;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            drag: matches!(s.get(Prop::Drag), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Drag, bool_to_value(self.drag));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_drag(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Drag, bool_to_value(v)) { return self; }
        Self { drag: v, ..self }
    }
}
impl StateView for DragState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{dusted}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DustedState {
    pub(crate) base_state: u32,
    pub dusted: u8,
}
impl DustedState {
    pub const BASE_STATE: u32 = 122;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            dusted: match s.get(Prop::Dusted) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Dusted, int_to_value(self.dusted));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_dusted(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Dusted, int_to_value(v)) { return self; }
        Self { dusted: v, ..self }
    }
}
impl StateView for DustedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{east, north, south, up, west}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EastNorthSouthUpWestState {
    pub(crate) base_state: u32,
    pub east: bool,
    pub north: bool,
    pub south: bool,
    pub up: bool,
    pub west: bool,
}
impl EastNorthSouthUpWestState {
    pub const BASE_STATE: u32 = 10505;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            east: matches!(s.get(Prop::East), Some(Value::True)),
            north: matches!(s.get(Prop::North), Some(Value::True)),
            south: matches!(s.get(Prop::South), Some(Value::True)),
            up: matches!(s.get(Prop::Up), Some(Value::True)),
            west: matches!(s.get(Prop::West), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::East, bool_to_value(self.east));
        let s = s.with(Prop::North, bool_to_value(self.north));
        let s = s.with(Prop::South, bool_to_value(self.south));
        let s = s.with(Prop::Up, bool_to_value(self.up));
        let s = s.with(Prop::West, bool_to_value(self.west));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_east(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::East, bool_to_value(v)) { return self; }
        Self { east: v, ..self }
    }
    pub const fn with_north(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::North, bool_to_value(v)) { return self; }
        Self { north: v, ..self }
    }
    pub const fn with_south(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::South, bool_to_value(v)) { return self; }
        Self { south: v, ..self }
    }
    pub const fn with_up(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Up, bool_to_value(v)) { return self; }
        Self { up: v, ..self }
    }
    pub const fn with_west(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::West, bool_to_value(v)) { return self; }
        Self { west: v, ..self }
    }
}
impl StateView for EastNorthSouthUpWestState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{eggs, hatch}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EggsHatchState {
    pub(crate) base_state: u32,
    pub eggs: u8,
    pub hatch: u8,
}
impl EggsHatchState {
    pub const BASE_STATE: u32 = 19276;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            eggs: match s.get(Prop::Eggs) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            hatch: match s.get(Prop::Hatch) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Eggs, int_to_value(self.eggs));
        let s = s.with(Prop::Hatch, int_to_value(self.hatch));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_eggs(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Eggs, int_to_value(v)) { return self; }
        Self { eggs: v, ..self }
    }
    pub const fn with_hatch(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Hatch, int_to_value(v)) { return self; }
        Self { hatch: v, ..self }
    }
}
impl StateView for EggsHatchState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{enabled, facing}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EnabledFacingState {
    pub(crate) base_state: u32,
    pub enabled: bool,
    pub facing: Facing,
}
impl EnabledFacingState {
    pub const BASE_STATE: u32 = 13493;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            enabled: matches!(s.get(Prop::Enabled), Some(Value::True)),
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::Down }, None => Facing::Down },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Enabled, bool_to_value(self.enabled));
        let s = s.with(Prop::Facing, self.facing.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_enabled(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Enabled, bool_to_value(v)) { return self; }
        Self { enabled: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
}
impl StateView for EnabledFacingState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{extended, facing}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ExtendedFacingState {
    pub(crate) base_state: u32,
    pub extended: bool,
    pub facing: Facing,
}
impl ExtendedFacingState {
    pub const BASE_STATE: u32 = 2350;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            extended: matches!(s.get(Prop::Extended), Some(Value::True)),
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Extended, bool_to_value(self.extended));
        let s = s.with(Prop::Facing, self.facing.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_extended(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Extended, bool_to_value(v)) { return self; }
        Self { extended: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
}
impl StateView for ExtendedFacingState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{eye, facing}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EyeFacingState {
    pub(crate) base_state: u32,
    pub eye: bool,
    pub facing: Facing,
}
impl EyeFacingState {
    pub const BASE_STATE: u32 = 11616;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            eye: matches!(s.get(Prop::Eye), Some(Value::True)),
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Eye, bool_to_value(self.eye));
        let s = s.with(Prop::Facing, self.facing.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_eye(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Eye, bool_to_value(v)) { return self; }
        Self { eye: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
}
impl StateView for EyeFacingState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{face, facing}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FaceFacingState {
    pub(crate) base_state: u32,
    pub face: Face,
    pub facing: Facing,
}
impl FaceFacingState {
    pub const BASE_STATE: u32 = 24958;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            face: match s.get(Prop::Face) { Some(v) => match Face::from_value(v) { Some(x) => x, None => Face::Floor }, None => Face::Floor },
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Face, self.face.to_value());
        let s = s.with(Prop::Facing, self.facing.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_face(self, v: Face) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Face, v.to_value()) { return self; }
        Self { face: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
}
impl StateView for FaceFacingState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, flower_amount}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingFlowerAmountState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub flower_amount: u8,
}
impl FacingFlowerAmountState {
    pub const BASE_STATE: u32 = 35781;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            flower_amount: match s.get(Prop::FlowerAmount) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::FlowerAmount, int_to_value(self.flower_amount));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_flower_amount(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::FlowerAmount, int_to_value(v)) { return self; }
        Self { flower_amount: v, ..self }
    }
}
impl StateView for FacingFlowerAmountState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, half, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingHalfWaterloggedState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub half: Half,
    pub waterlogged: bool,
}
impl FacingHalfWaterloggedState {
    pub const BASE_STATE: u32 = 35870;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            half: match s.get(Prop::Half) { Some(v) => match Half::from_value(v) { Some(x) => x, None => Half::Upper }, None => Half::Upper },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Half, self.half.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_half(self, v: Half) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Half, v.to_value()) { return self; }
        Self { half: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for FacingHalfWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, has_book, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingHasBookPoweredState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub has_book: bool,
    pub powered: bool,
}
impl FacingHasBookPoweredState {
    pub const BASE_STATE: u32 = 24970;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            has_book: matches!(s.get(Prop::HasBook), Some(Value::True)),
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::HasBook, bool_to_value(self.has_book));
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_has_book(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::HasBook, bool_to_value(v)) { return self; }
        Self { has_book: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for FacingHasBookPoweredState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, honey_level}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingHoneyLevelState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub honey_level: u8,
}
impl FacingHoneyLevelState {
    pub const BASE_STATE: u32 = 25954;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            honey_level: match s.get(Prop::HoneyLevel) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::HoneyLevel, int_to_value(self.honey_level));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_honey_level(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::HoneyLevel, int_to_value(v)) { return self; }
        Self { honey_level: v, ..self }
    }
}
impl StateView for FacingHoneyLevelState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, hydration, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingHydrationWaterloggedState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub hydration: u8,
    pub waterlogged: bool,
}
impl FacingHydrationWaterloggedState {
    pub const BASE_STATE: u32 = 19291;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            hydration: match s.get(Prop::Hydration) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Hydration, int_to_value(self.hydration));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_hydration(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Hydration, int_to_value(v)) { return self; }
        Self { hydration: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for FacingHydrationWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, lit, signal_fire, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingLitSignalFireWaterloggedState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub lit: bool,
    pub signal_fire: bool,
    pub waterlogged: bool,
}
impl FacingLitSignalFireWaterloggedState {
    pub const BASE_STATE: u32 = 25063;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            lit: matches!(s.get(Prop::Lit), Some(Value::True)),
            signal_fire: matches!(s.get(Prop::SignalFire), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Lit, bool_to_value(self.lit));
        let s = s.with(Prop::SignalFire, bool_to_value(self.signal_fire));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_lit(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Lit, bool_to_value(v)) { return self; }
        Self { lit: v, ..self }
    }
    pub const fn with_signal_fire(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::SignalFire, bool_to_value(v)) { return self; }
        Self { signal_fire: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for FacingLitSignalFireWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, lit}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingLitState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub lit: bool,
}
impl FacingLitState {
    pub const BASE_STATE: u32 = 6883;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            lit: matches!(s.get(Prop::Lit), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Lit, bool_to_value(self.lit));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_lit(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Lit, bool_to_value(v)) { return self; }
        Self { lit: v, ..self }
    }
}
impl StateView for FacingLitState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, occupied, part}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingOccupiedPartState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub occupied: bool,
    pub part: Part,
}
impl FacingOccupiedPartState {
    pub const BASE_STATE: u32 = 2030;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            occupied: matches!(s.get(Prop::Occupied), Some(Value::True)),
            part: match s.get(Prop::Part) { Some(v) => match Part::from_value(v) { Some(x) => x, None => Part::Head }, None => Part::Head },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Occupied, bool_to_value(self.occupied));
        let s = s.with(Prop::Part, self.part.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_occupied(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Occupied, bool_to_value(v)) { return self; }
        Self { occupied: v, ..self }
    }
    pub const fn with_part(self, v: Part) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Part, v.to_value()) { return self; }
        Self { part: v, ..self }
    }
}
impl StateView for FacingOccupiedPartState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, ominous, vault_state}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingOminousVaultStateState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub ominous: bool,
    pub vault_state: Value,
}
impl FacingOminousVaultStateState {
    pub const BASE_STATE: u32 = 37636;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            ominous: matches!(s.get(Prop::Ominous), Some(Value::True)),
            vault_state: match s.get(Prop::VaultState) { Some(v) => v, None => Value::False },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Ominous, bool_to_value(self.ominous));
        let s = s.with(Prop::VaultState, self.vault_state);
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_ominous(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Ominous, bool_to_value(v)) { return self; }
        Self { ominous: v, ..self }
    }
    pub const fn with_vault_state(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::VaultState, v) { return self; }
        Self { vault_state: v, ..self }
    }
}
impl StateView for FacingOminousVaultStateState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, open}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingOpenState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub open: bool,
}
impl FacingOpenState {
    pub const BASE_STATE: u32 = 24928;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            open: matches!(s.get(Prop::Open), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Open, bool_to_value(self.open));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_open(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Open, bool_to_value(v)) { return self; }
        Self { open: v, ..self }
    }
}
impl StateView for FacingOpenState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, power, sculk_sensor_phase, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingPowerSculkSensorPhaseWaterloggedState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub power: u8,
    pub sculk_sensor_phase: Value,
    pub waterlogged: bool,
}
impl FacingPowerSculkSensorPhaseWaterloggedState {
    pub const BASE_STATE: u32 = 32692;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            power: match s.get(Prop::Power) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            sculk_sensor_phase: match s.get(Prop::SculkSensorPhase) { Some(v) => v, None => Value::False },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Power, int_to_value(self.power));
        let s = s.with(Prop::SculkSensorPhase, self.sculk_sensor_phase);
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_power(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Power, int_to_value(v)) { return self; }
        Self { power: v, ..self }
    }
    pub const fn with_sculk_sensor_phase(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::SculkSensorPhase, v) { return self; }
        Self { sculk_sensor_phase: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for FacingPowerSculkSensorPhaseWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingPoweredState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub powered: bool,
}
impl FacingPoweredState {
    pub const BASE_STATE: u32 = 13127;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for FacingPoweredState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingPoweredState72 {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub powered: bool,
}
impl FacingPoweredState72 {
    pub const BASE_STATE: u32 = 17662;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for FacingPoweredState72 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, powered, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingPoweredWaterloggedState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub powered: bool,
    pub waterlogged: bool,
}
impl FacingPoweredWaterloggedState {
    pub const BASE_STATE: u32 = 35450;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for FacingPoweredWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, segment_amount}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingSegmentAmountState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub segment_amount: u8,
}
impl FacingSegmentAmountState {
    pub const BASE_STATE: u32 = 35813;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            segment_amount: match s.get(Prop::SegmentAmount) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::SegmentAmount, int_to_value(self.segment_amount));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_segment_amount(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::SegmentAmount, int_to_value(v)) { return self; }
        Self { segment_amount: v, ..self }
    }
}
impl StateView for FacingSegmentAmountState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, short, type}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingShortTypeState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub short: bool,
    pub type_: Value,
}
impl FacingShortTypeState {
    pub const BASE_STATE: u32 = 2385;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            short: matches!(s.get(Prop::Short), Some(Value::True)),
            type_: match s.get(Prop::Type) { Some(v) => v, None => Value::False },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Short, bool_to_value(self.short));
        let s = s.with(Prop::Type, self.type_);
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_short(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Short, bool_to_value(v)) { return self; }
        Self { short: v, ..self }
    }
    pub const fn with_type_(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Type, v) { return self; }
        Self { type_: v, ..self }
    }
}
impl StateView for FacingShortTypeState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, slot_0_occupied, slot_1_occupied, slot_2_occupied, slot_3_occupied, slot_4_occupied, slot_5_occupied}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingSlot0OccupiedSlot1OccupiedSlot2OccupiedSlot3OccupiedSlot4OccupiedSlot5OccupiedState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub slot_0_occupied: bool,
    pub slot_1_occupied: bool,
    pub slot_2_occupied: bool,
    pub slot_3_occupied: bool,
    pub slot_4_occupied: bool,
    pub slot_5_occupied: bool,
}
impl FacingSlot0OccupiedSlot1OccupiedSlot2OccupiedSlot3OccupiedSlot4OccupiedSlot5OccupiedState {
    pub const BASE_STATE: u32 = 3836;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            slot_0_occupied: matches!(s.get(Prop::Slot0Occupied), Some(Value::True)),
            slot_1_occupied: matches!(s.get(Prop::Slot1Occupied), Some(Value::True)),
            slot_2_occupied: matches!(s.get(Prop::Slot2Occupied), Some(Value::True)),
            slot_3_occupied: matches!(s.get(Prop::Slot3Occupied), Some(Value::True)),
            slot_4_occupied: matches!(s.get(Prop::Slot4Occupied), Some(Value::True)),
            slot_5_occupied: matches!(s.get(Prop::Slot5Occupied), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Slot0Occupied, bool_to_value(self.slot_0_occupied));
        let s = s.with(Prop::Slot1Occupied, bool_to_value(self.slot_1_occupied));
        let s = s.with(Prop::Slot2Occupied, bool_to_value(self.slot_2_occupied));
        let s = s.with(Prop::Slot3Occupied, bool_to_value(self.slot_3_occupied));
        let s = s.with(Prop::Slot4Occupied, bool_to_value(self.slot_4_occupied));
        let s = s.with(Prop::Slot5Occupied, bool_to_value(self.slot_5_occupied));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_slot_0_occupied(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Slot0Occupied, bool_to_value(v)) { return self; }
        Self { slot_0_occupied: v, ..self }
    }
    pub const fn with_slot_1_occupied(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Slot1Occupied, bool_to_value(v)) { return self; }
        Self { slot_1_occupied: v, ..self }
    }
    pub const fn with_slot_2_occupied(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Slot2Occupied, bool_to_value(v)) { return self; }
        Self { slot_2_occupied: v, ..self }
    }
    pub const fn with_slot_3_occupied(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Slot3Occupied, bool_to_value(v)) { return self; }
        Self { slot_3_occupied: v, ..self }
    }
    pub const fn with_slot_4_occupied(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Slot4Occupied, bool_to_value(v)) { return self; }
        Self { slot_4_occupied: v, ..self }
    }
    pub const fn with_slot_5_occupied(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Slot5Occupied, bool_to_value(v)) { return self; }
        Self { slot_5_occupied: v, ..self }
    }
}
impl StateView for FacingSlot0OccupiedSlot1OccupiedSlot2OccupiedSlot3OccupiedSlot4OccupiedSlot5OccupiedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingState {
    pub(crate) base_state: u32,
    pub facing: Facing,
}
impl FacingState {
    pub const BASE_STATE: u32 = 4927;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
}
impl StateView for FacingState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingState68 {
    pub(crate) base_state: u32,
    pub facing: Facing,
}
impl FacingState68 {
    pub const BASE_STATE: u32 = 17436;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
}
impl StateView for FacingState68 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, tilt, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingTiltWaterloggedState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub tilt: Value,
    pub waterlogged: bool,
}
impl FacingTiltWaterloggedState {
    pub const BASE_STATE: u32 = 35830;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            tilt: match s.get(Prop::Tilt) { Some(v) => v, None => Value::False },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Tilt, self.tilt);
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_tilt(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Tilt, v) { return self; }
        Self { tilt: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for FacingTiltWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, triggered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingTriggeredState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub triggered: bool,
}
impl FacingTriggeredState {
    pub const BASE_STATE: u32 = 665;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            triggered: matches!(s.get(Prop::Triggered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Triggered, bool_to_value(self.triggered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_triggered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Triggered, bool_to_value(v)) { return self; }
        Self { triggered: v, ..self }
    }
}
impl StateView for FacingTriggeredState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, type}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingTypeState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub type_: Value,
}
impl FacingTypeState {
    pub const BASE_STATE: u32 = 3801;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            type_: match s.get(Prop::Type) { Some(v) => v, None => Value::False },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Type, self.type_);
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_type_(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Type, v) { return self; }
        Self { type_: v, ..self }
    }
}
impl StateView for FacingTypeState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, type, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingTypeWaterloggedState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub type_: Value,
    pub waterlogged: bool,
}
impl FacingTypeWaterloggedState {
    pub const BASE_STATE: u32 = 5543;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            type_: match s.get(Prop::Type) { Some(v) => v, None => Value::False },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Type, self.type_);
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_type_(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Type, v) { return self; }
        Self { type_: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for FacingTypeWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingWaterloggedState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub waterlogged: bool,
}
impl FacingWaterloggedState {
    pub const BASE_STATE: u32 = 7307;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for FacingWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FacingWaterloggedState94 {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub waterlogged: bool,
}
impl FacingWaterloggedState94 {
    pub const BASE_STATE: u32 = 27589;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for FacingWaterloggedState94 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, in_wall, open, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FenceGateState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub in_wall: bool,
    pub open: bool,
    pub powered: bool,
}
impl FenceGateState {
    pub const BASE_STATE: u32 = 10793;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            in_wall: matches!(s.get(Prop::InWall), Some(Value::True)),
            open: matches!(s.get(Prop::Open), Some(Value::True)),
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::InWall, bool_to_value(self.in_wall));
        let s = s.with(Prop::Open, bool_to_value(self.open));
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_in_wall(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::InWall, bool_to_value(v)) { return self; }
        Self { in_wall: v, ..self }
    }
    pub const fn with_open(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Open, bool_to_value(v)) { return self; }
        Self { open: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for FenceGateState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{east, north, south, waterlogged, west}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FenceState {
    pub(crate) base_state: u32,
    pub east: bool,
    pub north: bool,
    pub south: bool,
    pub waterlogged: bool,
    pub west: bool,
}
impl FenceState {
    pub const BASE_STATE: u32 = 9048;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            east: matches!(s.get(Prop::East), Some(Value::True)),
            north: matches!(s.get(Prop::North), Some(Value::True)),
            south: matches!(s.get(Prop::South), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
            west: matches!(s.get(Prop::West), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::East, bool_to_value(self.east));
        let s = s.with(Prop::North, bool_to_value(self.north));
        let s = s.with(Prop::South, bool_to_value(self.south));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        let s = s.with(Prop::West, bool_to_value(self.west));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_east(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::East, bool_to_value(v)) { return self; }
        Self { east: v, ..self }
    }
    pub const fn with_north(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::North, bool_to_value(v)) { return self; }
        Self { north: v, ..self }
    }
    pub const fn with_south(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::South, bool_to_value(v)) { return self; }
        Self { south: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
    pub const fn with_west(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::West, bool_to_value(v)) { return self; }
        Self { west: v, ..self }
    }
}
impl StateView for FenceState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{half}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HalfState {
    pub(crate) base_state: u32,
    pub half: Half,
}
impl HalfState {
    pub const BASE_STATE: u32 = 2371;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            half: match s.get(Prop::Half) { Some(v) => match Half::from_value(v) { Some(x) => x, None => Half::Upper }, None => Half::Upper },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Half, self.half.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_half(self, v: Half) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Half, v.to_value()) { return self; }
        Self { half: v, ..self }
    }
}
impl StateView for HalfState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{hanging, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HangingWaterloggedState {
    pub(crate) base_state: u32,
    pub hanging: bool,
    pub waterlogged: bool,
}
impl HangingWaterloggedState {
    pub const BASE_STATE: u32 = 25023;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            hanging: matches!(s.get(Prop::Hanging), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Hanging, bool_to_value(self.hanging));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_hanging(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Hanging, bool_to_value(v)) { return self; }
        Self { hanging: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for HangingWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{has_bottle_0, has_bottle_1, has_bottle_2}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HasBottle0HasBottle1HasBottle2State {
    pub(crate) base_state: u32,
    pub has_bottle_0: bool,
    pub has_bottle_1: bool,
    pub has_bottle_2: bool,
}
impl HasBottle0HasBottle1HasBottle2State {
    pub const BASE_STATE: u32 = 11599;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            has_bottle_0: matches!(s.get(Prop::HasBottle0), Some(Value::True)),
            has_bottle_1: matches!(s.get(Prop::HasBottle1), Some(Value::True)),
            has_bottle_2: matches!(s.get(Prop::HasBottle2), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::HasBottle0, bool_to_value(self.has_bottle_0));
        let s = s.with(Prop::HasBottle1, bool_to_value(self.has_bottle_1));
        let s = s.with(Prop::HasBottle2, bool_to_value(self.has_bottle_2));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_has_bottle_0(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::HasBottle0, bool_to_value(v)) { return self; }
        Self { has_bottle_0: v, ..self }
    }
    pub const fn with_has_bottle_1(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::HasBottle1, bool_to_value(v)) { return self; }
        Self { has_bottle_1: v, ..self }
    }
    pub const fn with_has_bottle_2(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::HasBottle2, bool_to_value(v)) { return self; }
        Self { has_bottle_2: v, ..self }
    }
}
impl StateView for HasBottle0HasBottle1HasBottle2State {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{has_record, playlist_mode}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HasRecordPlaylistModeState {
    pub(crate) base_state: u32,
    pub has_record: bool,
    pub playlist_mode: bool,
}
impl HasRecordPlaylistModeState {
    pub const BASE_STATE: u32 = 9044;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            has_record: matches!(s.get(Prop::HasRecord), Some(Value::True)),
            playlist_mode: matches!(s.get(Prop::PlaylistMode), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::HasRecord, bool_to_value(self.has_record));
        let s = s.with(Prop::PlaylistMode, bool_to_value(self.playlist_mode));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_has_record(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::HasRecord, bool_to_value(v)) { return self; }
        Self { has_record: v, ..self }
    }
    pub const fn with_playlist_mode(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::PlaylistMode, bool_to_value(v)) { return self; }
        Self { playlist_mode: v, ..self }
    }
}
impl StateView for HasRecordPlaylistModeState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{hatch}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HatchState {
    pub(crate) base_state: u32,
    pub hatch: u8,
}
impl HatchState {
    pub const BASE_STATE: u32 = 19288;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            hatch: match s.get(Prop::Hatch) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Hatch, int_to_value(self.hatch));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_hatch(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Hatch, int_to_value(v)) { return self; }
        Self { hatch: v, ..self }
    }
}
impl StateView for HatchState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{instrument, note, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InstrumentNotePoweredState {
    pub(crate) base_state: u32,
    pub instrument: NoteInstrument,
    pub note: u8,
    pub powered: bool,
}
impl InstrumentNotePoweredState {
    pub const BASE_STATE: u32 = 680;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            instrument: match s.get(Prop::Instrument) { Some(v) => match NoteInstrument::from_value(v) { Some(x) => x, None => NoteInstrument::Harp }, None => NoteInstrument::Harp },
            note: match s.get(Prop::Note) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Instrument, self.instrument.to_value());
        let s = s.with(Prop::Note, int_to_value(self.note));
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_instrument(self, v: NoteInstrument) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Instrument, v.to_value()) { return self; }
        Self { instrument: v, ..self }
    }
    pub const fn with_note(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Note, int_to_value(v)) { return self; }
        Self { note: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for InstrumentNotePoweredState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{inverted, power}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct InvertedPowerState {
    pub(crate) base_state: u32,
    pub inverted: bool,
    pub power: u8,
}
impl InvertedPowerState {
    pub const BASE_STATE: u32 = 13459;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            inverted: matches!(s.get(Prop::Inverted), Some(Value::True)),
            power: match s.get(Prop::Power) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Inverted, bool_to_value(self.inverted));
        let s = s.with(Prop::Power, int_to_value(self.power));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_inverted(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Inverted, bool_to_value(v)) { return self; }
        Self { inverted: v, ..self }
    }
    pub const fn with_power(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Power, int_to_value(v)) { return self; }
        Self { power: v, ..self }
    }
}
impl StateView for InvertedPowerState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{layers}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LayersState {
    pub(crate) base_state: u32,
    pub layers: u8,
}
impl LayersState {
    pub const BASE_STATE: u32 = 8589;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            layers: match s.get(Prop::Layers) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Layers, int_to_value(self.layers));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_layers(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Layers, int_to_value(v)) { return self; }
        Self { layers: v, ..self }
    }
}
impl StateView for LayersState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{distance, persistent, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LeavesState {
    pub(crate) base_state: u32,
    pub distance: u8,
    pub persistent: bool,
    pub waterlogged: bool,
}
impl LeavesState {
    pub const BASE_STATE: u32 = 267;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            distance: match s.get(Prop::Distance) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            persistent: matches!(s.get(Prop::Persistent), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Distance, int_to_value(self.distance));
        let s = s.with(Prop::Persistent, bool_to_value(self.persistent));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_distance(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Distance, int_to_value(v)) { return self; }
        Self { distance: v, ..self }
    }
    pub const fn with_persistent(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Persistent, bool_to_value(v)) { return self; }
        Self { persistent: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for LeavesState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{level}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LevelState {
    pub(crate) base_state: u32,
    pub level: u8,
}
impl LevelState {
    pub const BASE_STATE: u32 = 89;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            level: match s.get(Prop::Level) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Level, int_to_value(self.level));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_level(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Level, int_to_value(v)) { return self; }
        Self { level: v, ..self }
    }
}
impl StateView for LevelState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{level}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LevelState53 {
    pub(crate) base_state: u32,
    pub level: u8,
}
impl LevelState53 {
    pub const BASE_STATE: u32 = 11608;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            level: match s.get(Prop::Level) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Level, int_to_value(self.level));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_level(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Level, int_to_value(v)) { return self; }
        Self { level: v, ..self }
    }
}
impl StateView for LevelState53 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{level}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LevelState90 {
    pub(crate) base_state: u32,
    pub level: u8,
}
impl LevelState90 {
    pub const BASE_STATE: u32 = 25929;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            level: match s.get(Prop::Level) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Level, int_to_value(self.level));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_level(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Level, int_to_value(v)) { return self; }
        Self { level: v, ..self }
    }
}
impl StateView for LevelState90 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{level, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LevelWaterloggedState {
    pub(crate) base_state: u32,
    pub level: u8,
    pub waterlogged: bool,
}
impl LevelWaterloggedState {
    pub const BASE_STATE: u32 = 14795;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            level: match s.get(Prop::Level) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Level, int_to_value(self.level));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_level(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Level, int_to_value(v)) { return self; }
        Self { level: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for LevelWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{face, facing, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LeverState {
    pub(crate) base_state: u32,
    pub face: Face,
    pub facing: Facing,
    pub powered: bool,
}
impl LeverState {
    pub const BASE_STATE: u32 = 8439;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            face: match s.get(Prop::Face) { Some(v) => match Face::from_value(v) { Some(x) => x, None => Face::Floor }, None => Face::Floor },
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Face, self.face.to_value());
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_face(self, v: Face) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Face, v.to_value()) { return self; }
        Self { face: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for LeverState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{lit}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LitState {
    pub(crate) base_state: u32,
    pub lit: bool,
}
impl LitState {
    pub const BASE_STATE: u32 = 8551;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            lit: matches!(s.get(Prop::Lit), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Lit, bool_to_value(self.lit));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_lit(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Lit, bool_to_value(v)) { return self; }
        Self { lit: v, ..self }
    }
}
impl StateView for LitState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{mode}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ModeState {
    pub(crate) base_state: u32,
    pub mode: Value,
}
impl ModeState {
    pub const BASE_STATE: u32 = 25908;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            mode: match s.get(Prop::Mode) { Some(v) => v, None => Value::False },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Mode, self.mode);
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_mode(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Mode, v) { return self; }
        Self { mode: v, ..self }
    }
}
impl StateView for ModeState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{mode}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ModeState89 {
    pub(crate) base_state: u32,
    pub mode: Value,
}
impl ModeState89 {
    pub const BASE_STATE: u32 = 25924;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            mode: match s.get(Prop::Mode) { Some(v) => v, None => Value::False },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Mode, self.mode);
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_mode(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Mode, v) { return self; }
        Self { mode: v, ..self }
    }
}
impl StateView for ModeState89 {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{moisture}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MoistureState {
    pub(crate) base_state: u32,
    pub moisture: u8,
}
impl MoistureState {
    pub const BASE_STATE: u32 = 6875;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            moisture: match s.get(Prop::Moisture) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Moisture, int_to_value(self.moisture));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_moisture(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Moisture, int_to_value(v)) { return self; }
        Self { moisture: v, ..self }
    }
}
impl StateView for MoistureState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{ominous, trial_spawner_state}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OminousTrialSpawnerStateState {
    pub(crate) base_state: u32,
    pub ominous: bool,
    pub trial_spawner_state: Value,
}
impl OminousTrialSpawnerStateState {
    pub const BASE_STATE: u32 = 37624;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            ominous: matches!(s.get(Prop::Ominous), Some(Value::True)),
            trial_spawner_state: match s.get(Prop::TrialSpawnerState) { Some(v) => v, None => Value::False },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Ominous, bool_to_value(self.ominous));
        let s = s.with(Prop::TrialSpawnerState, self.trial_spawner_state);
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_ominous(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Ominous, bool_to_value(v)) { return self; }
        Self { ominous: v, ..self }
    }
    pub const fn with_trial_spawner_state(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::TrialSpawnerState, v) { return self; }
        Self { trial_spawner_state: v, ..self }
    }
}
impl StateView for OminousTrialSpawnerStateState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{orientation}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OrientationState {
    pub(crate) base_state: u32,
    pub orientation: Orientation,
}
impl OrientationState {
    pub const BASE_STATE: u32 = 25912;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            orientation: match s.get(Prop::Orientation) { Some(v) => match Orientation::from_value(v) { Some(x) => x, None => Orientation::DownEast }, None => Orientation::DownEast },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Orientation, self.orientation.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_orientation(self, v: Orientation) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Orientation, v.to_value()) { return self; }
        Self { orientation: v, ..self }
    }
}
impl StateView for OrientationState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{pickles, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PicklesWaterloggedState {
    pub(crate) base_state: u32,
    pub pickles: u8,
    pub waterlogged: bool,
}
impl PicklesWaterloggedState {
    pub const BASE_STATE: u32 = 19453;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            pickles: match s.get(Prop::Pickles) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Pickles, int_to_value(self.pickles));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_pickles(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Pickles, int_to_value(v)) { return self; }
        Self { pickles: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for PicklesWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{potent_sulfur_state}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PotentSulfurStateState {
    pub(crate) base_state: u32,
    pub potent_sulfur_state: Value,
}
impl PotentSulfurStateState {
    pub const BASE_STATE: u32 = 28886;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            potent_sulfur_state: match s.get(Prop::PotentSulfurState) { Some(v) => v, None => Value::False },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::PotentSulfurState, self.potent_sulfur_state);
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_potent_sulfur_state(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::PotentSulfurState, v) { return self; }
        Self { potent_sulfur_state: v, ..self }
    }
}
impl StateView for PotentSulfurStateState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{power, sculk_sensor_phase, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PowerSculkSensorPhaseWaterloggedState {
    pub(crate) base_state: u32,
    pub power: u8,
    pub sculk_sensor_phase: Value,
    pub waterlogged: bool,
}
impl PowerSculkSensorPhaseWaterloggedState {
    pub const BASE_STATE: u32 = 32596;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            power: match s.get(Prop::Power) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            sculk_sensor_phase: match s.get(Prop::SculkSensorPhase) { Some(v) => v, None => Value::False },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Power, int_to_value(self.power));
        let s = s.with(Prop::SculkSensorPhase, self.sculk_sensor_phase);
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_power(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Power, int_to_value(v)) { return self; }
        Self { power: v, ..self }
    }
    pub const fn with_sculk_sensor_phase(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::SculkSensorPhase, v) { return self; }
        Self { sculk_sensor_phase: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for PowerSculkSensorPhaseWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{power}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PowerState {
    pub(crate) base_state: u32,
    pub power: u8,
}
impl PowerState {
    pub const BASE_STATE: u32 = 13411;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            power: match s.get(Prop::Power) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Power, int_to_value(self.power));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_power(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Power, int_to_value(v)) { return self; }
        Self { power: v, ..self }
    }
}
impl StateView for PowerState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{powered, rotation}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PoweredRotationState {
    pub(crate) base_state: u32,
    pub powered: bool,
    pub rotation: u8,
}
impl PoweredRotationState {
    pub const BASE_STATE: u32 = 13095;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
            rotation: match s.get(Prop::Rotation) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        let s = s.with(Prop::Rotation, int_to_value(self.rotation));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
    pub const fn with_rotation(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Rotation, int_to_value(v)) { return self; }
        Self { rotation: v, ..self }
    }
}
impl StateView for PoweredRotationState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{powered, shape, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PoweredShapeWaterloggedState {
    pub(crate) base_state: u32,
    pub powered: bool,
    pub shape: Value,
    pub waterlogged: bool,
}
impl PoweredShapeWaterloggedState {
    pub const BASE_STATE: u32 = 2302;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
            shape: match s.get(Prop::Shape) { Some(v) => v, None => Value::False },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        let s = s.with(Prop::Shape, self.shape);
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
    pub const fn with_shape(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Shape, v) { return self; }
        Self { shape: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for PoweredShapeWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PoweredState {
    pub(crate) base_state: u32,
    pub powered: bool,
}
impl PoweredState {
    pub const BASE_STATE: u32 = 8463;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for PoweredState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{lit, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RedstoneTorchState {
    pub(crate) base_state: u32,
    pub lit: bool,
    pub powered: bool,
}
impl RedstoneTorchState {
    pub const BASE_STATE: u32 = 34970;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            lit: matches!(s.get(Prop::Lit), Some(Value::True)),
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Lit, bool_to_value(self.lit));
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_lit(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Lit, bool_to_value(v)) { return self; }
        Self { lit: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for RedstoneTorchState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{east, north, power, south, west}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RedstoneWireState {
    pub(crate) base_state: u32,
    pub east: WireSide,
    pub north: WireSide,
    pub power: u8,
    pub south: WireSide,
    pub west: WireSide,
}
impl RedstoneWireState {
    pub const BASE_STATE: u32 = 5567;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            east: match s.get(Prop::East) { Some(v) => match WireSide::from_value(v) { Some(x) => x, None => WireSide::Up }, None => WireSide::Up },
            north: match s.get(Prop::North) { Some(v) => match WireSide::from_value(v) { Some(x) => x, None => WireSide::Up }, None => WireSide::Up },
            power: match s.get(Prop::Power) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            south: match s.get(Prop::South) { Some(v) => match WireSide::from_value(v) { Some(x) => x, None => WireSide::Up }, None => WireSide::Up },
            west: match s.get(Prop::West) { Some(v) => match WireSide::from_value(v) { Some(x) => x, None => WireSide::Up }, None => WireSide::Up },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::East, self.east.to_value());
        let s = s.with(Prop::North, self.north.to_value());
        let s = s.with(Prop::Power, int_to_value(self.power));
        let s = s.with(Prop::South, self.south.to_value());
        let s = s.with(Prop::West, self.west.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_east(self, v: WireSide) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::East, v.to_value()) { return self; }
        Self { east: v, ..self }
    }
    pub const fn with_north(self, v: WireSide) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::North, v.to_value()) { return self; }
        Self { north: v, ..self }
    }
    pub const fn with_power(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Power, int_to_value(v)) { return self; }
        Self { power: v, ..self }
    }
    pub const fn with_south(self, v: WireSide) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::South, v.to_value()) { return self; }
        Self { south: v, ..self }
    }
    pub const fn with_west(self, v: WireSide) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::West, v.to_value()) { return self; }
        Self { west: v, ..self }
    }
}
impl StateView for RedstoneWireState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{delay, facing, locked, powered}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RepeaterState {
    pub(crate) base_state: u32,
    pub delay: Delay,
    pub facing: Facing,
    pub locked: bool,
    pub powered: bool,
}
impl RepeaterState {
    pub const BASE_STATE: u32 = 9117;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            delay: match s.get(Prop::Delay) { Some(v) => match Delay::from_value(v) { Some(x) => x, None => Delay::D1 }, None => Delay::D1 },
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            locked: matches!(s.get(Prop::Locked), Some(Value::True)),
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Delay, self.delay.to_value());
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Locked, bool_to_value(self.locked));
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_delay(self, v: Delay) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Delay, v.to_value()) { return self; }
        Self { delay: v, ..self }
    }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_locked(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Locked, bool_to_value(v)) { return self; }
        Self { locked: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
}
impl StateView for RepeaterState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{rotation}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RotationState {
    pub(crate) base_state: u32,
    pub rotation: u8,
}
impl RotationState {
    pub const BASE_STATE: u32 = 15599;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            rotation: match s.get(Prop::Rotation) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Rotation, int_to_value(self.rotation));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_rotation(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Rotation, int_to_value(v)) { return self; }
        Self { rotation: v, ..self }
    }
}
impl StateView for RotationState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{rotation, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RotationWaterloggedState {
    pub(crate) base_state: u32,
    pub rotation: u8,
    pub waterlogged: bool,
}
impl RotationWaterloggedState {
    pub const BASE_STATE: u32 = 6891;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            rotation: match s.get(Prop::Rotation) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Rotation, int_to_value(self.rotation));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_rotation(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Rotation, int_to_value(v)) { return self; }
        Self { rotation: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for RotationWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{shape, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ShapeWaterloggedState {
    pub(crate) base_state: u32,
    pub shape: Value,
    pub waterlogged: bool,
}
impl ShapeWaterloggedState {
    pub const BASE_STATE: u32 = 7315;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            shape: match s.get(Prop::Shape) { Some(v) => v, None => Value::False },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Shape, self.shape);
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_shape(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Shape, v) { return self; }
        Self { shape: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for ShapeWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{type, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SlabState {
    pub(crate) base_state: u32,
    pub type_: SlabType,
    pub waterlogged: bool,
}
impl SlabState {
    pub const BASE_STATE: u32 = 3705;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            type_: match s.get(Prop::Type) { Some(v) => match SlabType::from_value(v) { Some(x) => x, None => SlabType::Top }, None => SlabType::Top },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Type, self.type_.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_type_(self, v: SlabType) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Type, v.to_value()) { return self; }
        Self { type_: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for SlabState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{snowy}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SnowyState {
    pub(crate) base_state: u32,
    pub snowy: bool,
}
impl SnowyState {
    pub const BASE_STATE: u32 = 8;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            snowy: matches!(s.get(Prop::Snowy), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Snowy, bool_to_value(self.snowy));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_snowy(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Snowy, bool_to_value(v)) { return self; }
        Self { snowy: v, ..self }
    }
}
impl StateView for SnowyState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{stage}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StageState {
    pub(crate) base_state: u32,
    pub stage: u8,
}
impl StageState {
    pub const BASE_STATE: u32 = 30;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            stage: match s.get(Prop::Stage) { Some(v) => match v.as_u8() { Some(n) => n, None => 0 }, None => 0 },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Stage, int_to_value(self.stage));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_stage(self, v: u8) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Stage, int_to_value(v)) { return self; }
        Self { stage: v, ..self }
    }
}
impl StateView for StageState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, half, shape, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct StairsState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub half: Half,
    pub shape: StairShape,
    pub waterlogged: bool,
}
impl StairsState {
    pub const BASE_STATE: u32 = 2425;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            half: match s.get(Prop::Half) { Some(v) => match Half::from_value(v) { Some(x) => x, None => Half::Top }, None => Half::Top },
            shape: match s.get(Prop::Shape) { Some(v) => match StairShape::from_value(v) { Some(x) => x, None => StairShape::Straight }, None => StairShape::Straight },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Half, self.half.to_value());
        let s = s.with(Prop::Shape, self.shape.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_half(self, v: Half) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Half, v.to_value()) { return self; }
        Self { half: v, ..self }
    }
    pub const fn with_shape(self, v: StairShape) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Shape, v.to_value()) { return self; }
        Self { shape: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for StairsState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{thickness, vertical_direction, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ThicknessVerticalDirectionWaterloggedState {
    pub(crate) base_state: u32,
    pub thickness: Value,
    pub vertical_direction: VerticalDirection,
    pub waterlogged: bool,
}
impl ThicknessVerticalDirectionWaterloggedState {
    pub const BASE_STATE: u32 = 35683;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            thickness: match s.get(Prop::Thickness) { Some(v) => v, None => Value::False },
            vertical_direction: match s.get(Prop::VerticalDirection) { Some(v) => match VerticalDirection::from_value(v) { Some(x) => x, None => VerticalDirection::Up }, None => VerticalDirection::Up },
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Thickness, self.thickness);
        let s = s.with(Prop::VerticalDirection, self.vertical_direction.to_value());
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_thickness(self, v: Value) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Thickness, v) { return self; }
        Self { thickness: v, ..self }
    }
    pub const fn with_vertical_direction(self, v: VerticalDirection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::VerticalDirection, v.to_value()) { return self; }
        Self { vertical_direction: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for ThicknessVerticalDirectionWaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{tip}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TipState {
    pub(crate) base_state: u32,
    pub tip: bool,
}
impl TipState {
    pub const BASE_STATE: u32 = 37833;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            tip: matches!(s.get(Prop::Tip), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Tip, bool_to_value(self.tip));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_tip(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Tip, bool_to_value(v)) { return self; }
        Self { tip: v, ..self }
    }
}
impl StateView for TipState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{facing, half, open, powered, waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TrapdoorState {
    pub(crate) base_state: u32,
    pub facing: Facing,
    pub half: Half,
    pub open: bool,
    pub powered: bool,
    pub waterlogged: bool,
}
impl TrapdoorState {
    pub const BASE_STATE: u32 = 9197;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            facing: match s.get(Prop::Facing) { Some(v) => match Facing::from_value(v) { Some(x) => x, None => Facing::North }, None => Facing::North },
            half: match s.get(Prop::Half) { Some(v) => match Half::from_value(v) { Some(x) => x, None => Half::Top }, None => Half::Top },
            open: matches!(s.get(Prop::Open), Some(Value::True)),
            powered: matches!(s.get(Prop::Powered), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Facing, self.facing.to_value());
        let s = s.with(Prop::Half, self.half.to_value());
        let s = s.with(Prop::Open, bool_to_value(self.open));
        let s = s.with(Prop::Powered, bool_to_value(self.powered));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_facing(self, v: Facing) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Facing, v.to_value()) { return self; }
        Self { facing: v, ..self }
    }
    pub const fn with_half(self, v: Half) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Half, v.to_value()) { return self; }
        Self { half: v, ..self }
    }
    pub const fn with_open(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Open, bool_to_value(v)) { return self; }
        Self { open: v, ..self }
    }
    pub const fn with_powered(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Powered, bool_to_value(v)) { return self; }
        Self { powered: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for TrapdoorState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{unstable}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct UnstableState {
    pub(crate) base_state: u32,
    pub unstable: bool,
}
impl UnstableState {
    pub const BASE_STATE: u32 = 3833;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            unstable: matches!(s.get(Prop::Unstable), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Unstable, bool_to_value(self.unstable));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_unstable(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Unstable, bool_to_value(v)) { return self; }
        Self { unstable: v, ..self }
    }
}
impl StateView for UnstableState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{east, north, south, up, waterlogged, west}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WallState {
    pub(crate) base_state: u32,
    pub east: WallConnection,
    pub north: WallConnection,
    pub south: WallConnection,
    pub up: bool,
    pub waterlogged: bool,
    pub west: WallConnection,
}
impl WallState {
    pub const BASE_STATE: u32 = 8686;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            east: match s.get(Prop::East) { Some(v) => match WallConnection::from_value(v) { Some(x) => x, None => WallConnection::None }, None => WallConnection::None },
            north: match s.get(Prop::North) { Some(v) => match WallConnection::from_value(v) { Some(x) => x, None => WallConnection::None }, None => WallConnection::None },
            south: match s.get(Prop::South) { Some(v) => match WallConnection::from_value(v) { Some(x) => x, None => WallConnection::None }, None => WallConnection::None },
            up: matches!(s.get(Prop::Up), Some(Value::True)),
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
            west: match s.get(Prop::West) { Some(v) => match WallConnection::from_value(v) { Some(x) => x, None => WallConnection::None }, None => WallConnection::None },
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::East, self.east.to_value());
        let s = s.with(Prop::North, self.north.to_value());
        let s = s.with(Prop::South, self.south.to_value());
        let s = s.with(Prop::Up, bool_to_value(self.up));
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        let s = s.with(Prop::West, self.west.to_value());
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_east(self, v: WallConnection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::East, v.to_value()) { return self; }
        Self { east: v, ..self }
    }
    pub const fn with_north(self, v: WallConnection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::North, v.to_value()) { return self; }
        Self { north: v, ..self }
    }
    pub const fn with_south(self, v: WallConnection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::South, v.to_value()) { return self; }
        Self { south: v, ..self }
    }
    pub const fn with_up(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Up, bool_to_value(v)) { return self; }
        Self { up: v, ..self }
    }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
    pub const fn with_west(self, v: WallConnection) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::West, v.to_value()) { return self; }
        Self { west: v, ..self }
    }
}
impl StateView for WallState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Strongly typed state for property set `{waterlogged}`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WaterloggedState {
    pub(crate) base_state: u32,
    pub waterlogged: bool,
}
impl WaterloggedState {
    pub const BASE_STATE: u32 = 169;
    pub const fn from_id(id: u32) -> Self {
        let s = BlockState(id);
        Self {
            base_state: BLOCK_SCHEMAS[kind_of(id) as usize].base,
            waterlogged: matches!(s.get(Prop::Waterlogged), Some(Value::True)),
        }
    }
    pub const fn to_id(&self) -> u32 {
        let s = BlockState(self.base_state);
        let s = s.with(Prop::Waterlogged, bool_to_value(self.waterlogged));
        s.to_id()
    }
    pub const fn as_block_state(&self) -> BlockState { BlockState(self.to_id()) }
    pub const fn with_waterlogged(self, v: bool) -> Self {
        if !prop_accepts(kind_of(self.base_state), Prop::Waterlogged, bool_to_value(v)) { return self; }
        Self { waterlogged: v, ..self }
    }
}
impl StateView for WaterloggedState {
    fn state_id(&self) -> u32 { self.to_id() }
}

/// Buttons share the lever's `(face, facing, powered)` state schema in 26.4.1.
pub type ButtonState = LeverState;

const fn rt_age_berries_state(id: u32) -> u32 { AgeBerriesState::from_id(id).to_id() }
const fn rt_age_east_north_south_up_west_state(id: u32) -> u32 { AgeEastNorthSouthUpWestState::from_id(id).to_id() }
const fn rt_age_facing_state(id: u32) -> u32 { AgeFacingState::from_id(id).to_id() }
const fn rt_age_facing_state56(id: u32) -> u32 { AgeFacingState56::from_id(id).to_id() }
const fn rt_age_half_state(id: u32) -> u32 { AgeHalfState::from_id(id).to_id() }
const fn rt_age_hanging_stage_waterlogged_state(id: u32) -> u32 { AgeHangingStageWaterloggedState::from_id(id).to_id() }
const fn rt_age_leaves_stage_state(id: u32) -> u32 { AgeLeavesStageState::from_id(id).to_id() }
const fn rt_age_state(id: u32) -> u32 { AgeState::from_id(id).to_id() }
const fn rt_age_state39(id: u32) -> u32 { AgeState39::from_id(id).to_id() }
const fn rt_age_state51(id: u32) -> u32 { AgeState51::from_id(id).to_id() }
const fn rt_age_state69(id: u32) -> u32 { AgeState69::from_id(id).to_id() }
const fn rt_age_state70(id: u32) -> u32 { AgeState70::from_id(id).to_id() }
const fn rt_age_state73(id: u32) -> u32 { AgeState73::from_id(id).to_id() }
const fn rt_attached_disarmed_east_north_powered_south_west_state(id: u32) -> u32 { AttachedDisarmedEastNorthPoweredSouthWestState::from_id(id).to_id() }
const fn rt_attached_facing_powered_state(id: u32) -> u32 { AttachedFacingPoweredState::from_id(id).to_id() }
const fn rt_attached_rotation_waterlogged_state(id: u32) -> u32 { AttachedRotationWaterloggedState::from_id(id).to_id() }
const fn rt_attached_thickness_vertical_direction_waterlogged_state(id: u32) -> u32 { AttachedThicknessVerticalDirectionWaterloggedState::from_id(id).to_id() }
const fn rt_attachment_facing_powered_state(id: u32) -> u32 { AttachmentFacingPoweredState::from_id(id).to_id() }
const fn rt_axis_creaking_heart_state_natural_state(id: u32) -> u32 { AxisCreakingHeartStateNaturalState::from_id(id).to_id() }
const fn rt_axis_state(id: u32) -> u32 { AxisState::from_id(id).to_id() }
const fn rt_axis_state42(id: u32) -> u32 { AxisState42::from_id(id).to_id() }
const fn rt_axis_waterlogged_state(id: u32) -> u32 { AxisWaterloggedState::from_id(id).to_id() }
const fn rt_berries_state(id: u32) -> u32 { BerriesState::from_id(id).to_id() }
const fn rt_bites_state(id: u32) -> u32 { BitesState::from_id(id).to_id() }
const fn rt_bloom_state(id: u32) -> u32 { BloomState::from_id(id).to_id() }
const fn rt_bottom_distance_waterlogged_state(id: u32) -> u32 { BottomDistanceWaterloggedState::from_id(id).to_id() }
const fn rt_bottom_east_north_south_west_state(id: u32) -> u32 { BottomEastNorthSouthWestState::from_id(id).to_id() }
const fn rt_can_summon_shrieking_waterlogged_state(id: u32) -> u32 { CanSummonShriekingWaterloggedState::from_id(id).to_id() }
const fn rt_candle_state(id: u32) -> u32 { CandleState::from_id(id).to_id() }
const fn rt_charges_state(id: u32) -> u32 { ChargesState::from_id(id).to_id() }
const fn rt_comparator_state(id: u32) -> u32 { ComparatorState::from_id(id).to_id() }
const fn rt_conditional_facing_state(id: u32) -> u32 { ConditionalFacingState::from_id(id).to_id() }
const fn rt_copper_golem_pose_facing_waterlogged_state(id: u32) -> u32 { CopperGolemPoseFacingWaterloggedState::from_id(id).to_id() }
const fn rt_copper_grate_state(id: u32) -> u32 { CopperGrateState::from_id(id).to_id() }
const fn rt_cracked_facing_waterlogged_state(id: u32) -> u32 { CrackedFacingWaterloggedState::from_id(id).to_id() }
const fn rt_crafting_orientation_triggered_state(id: u32) -> u32 { CraftingOrientationTriggeredState::from_id(id).to_id() }
const fn rt_door_state(id: u32) -> u32 { DoorState::from_id(id).to_id() }
const fn rt_down_east_north_south_up_waterlogged_west_state(id: u32) -> u32 { DownEastNorthSouthUpWaterloggedWestState::from_id(id).to_id() }
const fn rt_down_east_north_south_up_west_state(id: u32) -> u32 { DownEastNorthSouthUpWestState::from_id(id).to_id() }
const fn rt_drag_state(id: u32) -> u32 { DragState::from_id(id).to_id() }
const fn rt_dusted_state(id: u32) -> u32 { DustedState::from_id(id).to_id() }
const fn rt_east_north_south_up_west_state(id: u32) -> u32 { EastNorthSouthUpWestState::from_id(id).to_id() }
const fn rt_eggs_hatch_state(id: u32) -> u32 { EggsHatchState::from_id(id).to_id() }
const fn rt_enabled_facing_state(id: u32) -> u32 { EnabledFacingState::from_id(id).to_id() }
const fn rt_extended_facing_state(id: u32) -> u32 { ExtendedFacingState::from_id(id).to_id() }
const fn rt_eye_facing_state(id: u32) -> u32 { EyeFacingState::from_id(id).to_id() }
const fn rt_face_facing_state(id: u32) -> u32 { FaceFacingState::from_id(id).to_id() }
const fn rt_facing_flower_amount_state(id: u32) -> u32 { FacingFlowerAmountState::from_id(id).to_id() }
const fn rt_facing_half_waterlogged_state(id: u32) -> u32 { FacingHalfWaterloggedState::from_id(id).to_id() }
const fn rt_facing_has_book_powered_state(id: u32) -> u32 { FacingHasBookPoweredState::from_id(id).to_id() }
const fn rt_facing_honey_level_state(id: u32) -> u32 { FacingHoneyLevelState::from_id(id).to_id() }
const fn rt_facing_hydration_waterlogged_state(id: u32) -> u32 { FacingHydrationWaterloggedState::from_id(id).to_id() }
const fn rt_facing_lit_signal_fire_waterlogged_state(id: u32) -> u32 { FacingLitSignalFireWaterloggedState::from_id(id).to_id() }
const fn rt_facing_lit_state(id: u32) -> u32 { FacingLitState::from_id(id).to_id() }
const fn rt_facing_occupied_part_state(id: u32) -> u32 { FacingOccupiedPartState::from_id(id).to_id() }
const fn rt_facing_ominous_vault_state_state(id: u32) -> u32 { FacingOminousVaultStateState::from_id(id).to_id() }
const fn rt_facing_open_state(id: u32) -> u32 { FacingOpenState::from_id(id).to_id() }
const fn rt_facing_power_sculk_sensor_phase_waterlogged_state(id: u32) -> u32 { FacingPowerSculkSensorPhaseWaterloggedState::from_id(id).to_id() }
const fn rt_facing_powered_state(id: u32) -> u32 { FacingPoweredState::from_id(id).to_id() }
const fn rt_facing_powered_state72(id: u32) -> u32 { FacingPoweredState72::from_id(id).to_id() }
const fn rt_facing_powered_waterlogged_state(id: u32) -> u32 { FacingPoweredWaterloggedState::from_id(id).to_id() }
const fn rt_facing_segment_amount_state(id: u32) -> u32 { FacingSegmentAmountState::from_id(id).to_id() }
const fn rt_facing_short_type_state(id: u32) -> u32 { FacingShortTypeState::from_id(id).to_id() }
const fn rt_facing_slot0_occupied_slot1_occupied_slot2_occupied_slot3_occupied_slot4_occupied_slot5_occupied_state(id: u32) -> u32 { FacingSlot0OccupiedSlot1OccupiedSlot2OccupiedSlot3OccupiedSlot4OccupiedSlot5OccupiedState::from_id(id).to_id() }
const fn rt_facing_state(id: u32) -> u32 { FacingState::from_id(id).to_id() }
const fn rt_facing_state68(id: u32) -> u32 { FacingState68::from_id(id).to_id() }
const fn rt_facing_tilt_waterlogged_state(id: u32) -> u32 { FacingTiltWaterloggedState::from_id(id).to_id() }
const fn rt_facing_triggered_state(id: u32) -> u32 { FacingTriggeredState::from_id(id).to_id() }
const fn rt_facing_type_state(id: u32) -> u32 { FacingTypeState::from_id(id).to_id() }
const fn rt_facing_type_waterlogged_state(id: u32) -> u32 { FacingTypeWaterloggedState::from_id(id).to_id() }
const fn rt_facing_waterlogged_state(id: u32) -> u32 { FacingWaterloggedState::from_id(id).to_id() }
const fn rt_facing_waterlogged_state94(id: u32) -> u32 { FacingWaterloggedState94::from_id(id).to_id() }
const fn rt_fence_gate_state(id: u32) -> u32 { FenceGateState::from_id(id).to_id() }
const fn rt_fence_state(id: u32) -> u32 { FenceState::from_id(id).to_id() }
const fn rt_half_state(id: u32) -> u32 { HalfState::from_id(id).to_id() }
const fn rt_hanging_waterlogged_state(id: u32) -> u32 { HangingWaterloggedState::from_id(id).to_id() }
const fn rt_has_bottle0_has_bottle1_has_bottle2_state(id: u32) -> u32 { HasBottle0HasBottle1HasBottle2State::from_id(id).to_id() }
const fn rt_has_record_playlist_mode_state(id: u32) -> u32 { HasRecordPlaylistModeState::from_id(id).to_id() }
const fn rt_hatch_state(id: u32) -> u32 { HatchState::from_id(id).to_id() }
const fn rt_instrument_note_powered_state(id: u32) -> u32 { InstrumentNotePoweredState::from_id(id).to_id() }
const fn rt_inverted_power_state(id: u32) -> u32 { InvertedPowerState::from_id(id).to_id() }
const fn rt_layers_state(id: u32) -> u32 { LayersState::from_id(id).to_id() }
const fn rt_leaves_state(id: u32) -> u32 { LeavesState::from_id(id).to_id() }
const fn rt_level_state(id: u32) -> u32 { LevelState::from_id(id).to_id() }
const fn rt_level_state53(id: u32) -> u32 { LevelState53::from_id(id).to_id() }
const fn rt_level_state90(id: u32) -> u32 { LevelState90::from_id(id).to_id() }
const fn rt_level_waterlogged_state(id: u32) -> u32 { LevelWaterloggedState::from_id(id).to_id() }
const fn rt_lever_state(id: u32) -> u32 { LeverState::from_id(id).to_id() }
const fn rt_lit_state(id: u32) -> u32 { LitState::from_id(id).to_id() }
const fn rt_mode_state(id: u32) -> u32 { ModeState::from_id(id).to_id() }
const fn rt_mode_state89(id: u32) -> u32 { ModeState89::from_id(id).to_id() }
const fn rt_moisture_state(id: u32) -> u32 { MoistureState::from_id(id).to_id() }
const fn rt_ominous_trial_spawner_state_state(id: u32) -> u32 { OminousTrialSpawnerStateState::from_id(id).to_id() }
const fn rt_orientation_state(id: u32) -> u32 { OrientationState::from_id(id).to_id() }
const fn rt_pickles_waterlogged_state(id: u32) -> u32 { PicklesWaterloggedState::from_id(id).to_id() }
const fn rt_potent_sulfur_state_state(id: u32) -> u32 { PotentSulfurStateState::from_id(id).to_id() }
const fn rt_power_sculk_sensor_phase_waterlogged_state(id: u32) -> u32 { PowerSculkSensorPhaseWaterloggedState::from_id(id).to_id() }
const fn rt_power_state(id: u32) -> u32 { PowerState::from_id(id).to_id() }
const fn rt_powered_rotation_state(id: u32) -> u32 { PoweredRotationState::from_id(id).to_id() }
const fn rt_powered_shape_waterlogged_state(id: u32) -> u32 { PoweredShapeWaterloggedState::from_id(id).to_id() }
const fn rt_powered_state(id: u32) -> u32 { PoweredState::from_id(id).to_id() }
const fn rt_redstone_torch_state(id: u32) -> u32 { RedstoneTorchState::from_id(id).to_id() }
const fn rt_redstone_wire_state(id: u32) -> u32 { RedstoneWireState::from_id(id).to_id() }
const fn rt_repeater_state(id: u32) -> u32 { RepeaterState::from_id(id).to_id() }
const fn rt_rotation_state(id: u32) -> u32 { RotationState::from_id(id).to_id() }
const fn rt_rotation_waterlogged_state(id: u32) -> u32 { RotationWaterloggedState::from_id(id).to_id() }
const fn rt_shape_waterlogged_state(id: u32) -> u32 { ShapeWaterloggedState::from_id(id).to_id() }
const fn rt_slab_state(id: u32) -> u32 { SlabState::from_id(id).to_id() }
const fn rt_snowy_state(id: u32) -> u32 { SnowyState::from_id(id).to_id() }
const fn rt_stage_state(id: u32) -> u32 { StageState::from_id(id).to_id() }
const fn rt_stairs_state(id: u32) -> u32 { StairsState::from_id(id).to_id() }
const fn rt_thickness_vertical_direction_waterlogged_state(id: u32) -> u32 { ThicknessVerticalDirectionWaterloggedState::from_id(id).to_id() }
const fn rt_tip_state(id: u32) -> u32 { TipState::from_id(id).to_id() }
const fn rt_trapdoor_state(id: u32) -> u32 { TrapdoorState::from_id(id).to_id() }
const fn rt_unstable_state(id: u32) -> u32 { UnstableState::from_id(id).to_id() }
const fn rt_wall_state(id: u32) -> u32 { WallState::from_id(id).to_id() }
const fn rt_waterlogged_state(id: u32) -> u32 { WaterloggedState::from_id(id).to_id() }
pub const FAMILY_ROUNDTRIP: [Option<fn(u32) -> u32>; 1311] = [
    None, None, None, None,
    None, None, None, None,
    Some(rt_snowy_state), None, None, Some(rt_snowy_state),
    None, None, None, None,
    None, None, None, None,
    Some(rt_axis_state), None, None, None,
    None, None, Some(rt_stage_state), Some(rt_stage_state),
    Some(rt_stage_state), Some(rt_stage_state), Some(rt_stage_state), Some(rt_stage_state),
    Some(rt_stage_state), Some(rt_stage_state), Some(rt_age_hanging_stage_waterlogged_state), Some(rt_stage_state),
    None, Some(rt_level_state), Some(rt_level_state), None,
    Some(rt_dusted_state), None, None, Some(rt_dusted_state),
    None, None, None, None,
    None, None, None, Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_waterlogged_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_leaves_state), Some(rt_leaves_state),
    Some(rt_leaves_state), Some(rt_leaves_state), Some(rt_leaves_state), Some(rt_leaves_state),
    Some(rt_leaves_state), Some(rt_leaves_state), Some(rt_leaves_state), Some(rt_leaves_state),
    Some(rt_leaves_state), Some(rt_leaves_state), Some(rt_leaves_state), Some(rt_leaves_state),
    None, None, None, None,
    None, None, Some(rt_facing_triggered_state), None,
    None, None, Some(rt_instrument_note_powered_state), Some(rt_facing_occupied_part_state),
    Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state),
    Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state),
    Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state),
    Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state), Some(rt_facing_occupied_part_state),
    Some(rt_powered_shape_waterlogged_state), Some(rt_powered_shape_waterlogged_state), Some(rt_extended_facing_state), None,
    None, None, None, None,
    None, None, None, None,
    Some(rt_half_state), Some(rt_extended_facing_state), Some(rt_facing_short_type_state), None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_facing_type_state),
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    Some(rt_unstable_state), None, Some(rt_facing_slot0_occupied_slot1_occupied_slot2_occupied_slot3_occupied_slot4_occupied_slot5_occupied_state), Some(rt_copper_grate_state),
    Some(rt_copper_grate_state), Some(rt_copper_grate_state), Some(rt_copper_grate_state), Some(rt_copper_grate_state),
    Some(rt_copper_grate_state), Some(rt_copper_grate_state), Some(rt_copper_grate_state), Some(rt_copper_grate_state),
    Some(rt_copper_grate_state), Some(rt_copper_grate_state), Some(rt_copper_grate_state), Some(rt_copper_grate_state),
    None, None, None, Some(rt_facing_state),
    Some(rt_age_east_north_south_up_west_state), None, None, Some(rt_axis_creaking_heart_state_natural_state),
    Some(rt_stairs_state), Some(rt_facing_type_waterlogged_state), Some(rt_redstone_wire_state), None,
    None, None, None, Some(rt_age_state),
    Some(rt_moisture_state), Some(rt_facing_lit_state), Some(rt_rotation_waterlogged_state), Some(rt_rotation_waterlogged_state),
    Some(rt_rotation_waterlogged_state), Some(rt_rotation_waterlogged_state), Some(rt_rotation_waterlogged_state), Some(rt_rotation_waterlogged_state),
    Some(rt_rotation_waterlogged_state), Some(rt_rotation_waterlogged_state), Some(rt_rotation_waterlogged_state), Some(rt_rotation_waterlogged_state),
    Some(rt_rotation_waterlogged_state), Some(rt_door_state), Some(rt_facing_waterlogged_state), Some(rt_shape_waterlogged_state),
    Some(rt_stairs_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_attached_rotation_waterlogged_state), Some(rt_attached_rotation_waterlogged_state), Some(rt_attached_rotation_waterlogged_state), Some(rt_attached_rotation_waterlogged_state),
    Some(rt_attached_rotation_waterlogged_state), Some(rt_attached_rotation_waterlogged_state), Some(rt_attached_rotation_waterlogged_state), Some(rt_attached_rotation_waterlogged_state),
    Some(rt_attached_rotation_waterlogged_state), Some(rt_attached_rotation_waterlogged_state), Some(rt_attached_rotation_waterlogged_state), Some(rt_attached_rotation_waterlogged_state),
    Some(rt_attached_rotation_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_lever_state), Some(rt_powered_state),
    Some(rt_door_state), Some(rt_powered_state), Some(rt_powered_state), Some(rt_powered_state),
    Some(rt_powered_state), Some(rt_powered_state), Some(rt_powered_state), Some(rt_powered_state),
    Some(rt_powered_state), Some(rt_powered_state), Some(rt_powered_state), Some(rt_powered_state),
    Some(rt_lit_state), Some(rt_lit_state), Some(rt_lit_state), Some(rt_facing_lit_state),
    Some(rt_lever_state), Some(rt_layers_state), None, None,
    None, Some(rt_slab_state), Some(rt_stairs_state), Some(rt_wall_state),
    Some(rt_age_state39), None, None, Some(rt_age_state39),
    Some(rt_has_record_playlist_mode_state), Some(rt_fence_state), None, None,
    None, Some(rt_axis_state), Some(rt_axis_state), None,
    Some(rt_facing_state), None, Some(rt_facing_state), None,
    Some(rt_axis_state42), Some(rt_facing_state), Some(rt_facing_state), Some(rt_bites_state),
    Some(rt_repeater_state), None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, Some(rt_trapdoor_state), Some(rt_trapdoor_state), Some(rt_trapdoor_state),
    Some(rt_trapdoor_state), Some(rt_trapdoor_state), Some(rt_trapdoor_state), Some(rt_trapdoor_state),
    Some(rt_trapdoor_state), Some(rt_trapdoor_state), Some(rt_trapdoor_state), Some(rt_trapdoor_state),
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    Some(rt_down_east_north_south_up_west_state), Some(rt_down_east_north_south_up_west_state), Some(rt_down_east_north_south_up_west_state), Some(rt_fence_state),
    Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state),
    Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state),
    Some(rt_axis_waterlogged_state), Some(rt_axis_waterlogged_state), Some(rt_axis_waterlogged_state), Some(rt_axis_waterlogged_state),
    Some(rt_axis_waterlogged_state), Some(rt_axis_waterlogged_state), Some(rt_axis_waterlogged_state), Some(rt_axis_waterlogged_state),
    Some(rt_axis_waterlogged_state), Some(rt_fence_state), None, None,
    Some(rt_facing_state), Some(rt_facing_state), Some(rt_age_state), Some(rt_age_state),
    Some(rt_east_north_south_up_west_state), Some(rt_down_east_north_south_up_waterlogged_west_state), Some(rt_down_east_north_south_up_waterlogged_west_state), Some(rt_fence_gate_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_snowy_state),
    None, None, None, Some(rt_stairs_state),
    Some(rt_slab_state), Some(rt_wall_state), None, None,
    Some(rt_fence_state), Some(rt_stairs_state), Some(rt_age_state51), None,
    Some(rt_has_bottle0_has_bottle1_has_bottle2_state), None, Some(rt_level_state53), None,
    Some(rt_level_state53), None, Some(rt_eye_facing_state), None,
    None, Some(rt_lit_state), Some(rt_age_facing_state), Some(rt_age_facing_state56),
    Some(rt_stairs_state), None, None, Some(rt_facing_waterlogged_state),
    Some(rt_attached_facing_powered_state), Some(rt_attached_disarmed_east_north_powered_south_west_state), None, Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_conditional_facing_state), None,
    Some(rt_wall_state), Some(rt_wall_state), None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, Some(rt_age_state), Some(rt_age_state), Some(rt_lever_state),
    Some(rt_lever_state), Some(rt_lever_state), Some(rt_lever_state), Some(rt_lever_state),
    Some(rt_lever_state), Some(rt_lever_state), Some(rt_lever_state), Some(rt_lever_state),
    Some(rt_lever_state), Some(rt_lever_state), Some(rt_powered_rotation_state), Some(rt_facing_powered_state),
    Some(rt_powered_rotation_state), Some(rt_facing_powered_state), Some(rt_powered_rotation_state), Some(rt_facing_powered_state),
    Some(rt_powered_rotation_state), Some(rt_facing_powered_state), Some(rt_powered_rotation_state), Some(rt_facing_powered_state),
    Some(rt_powered_rotation_state), Some(rt_facing_powered_state), Some(rt_powered_rotation_state), Some(rt_facing_powered_state),
    Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_type_waterlogged_state),
    Some(rt_power_state), Some(rt_power_state), Some(rt_comparator_state), Some(rt_inverted_power_state),
    None, None, Some(rt_enabled_facing_state), None,
    None, Some(rt_axis_state), Some(rt_stairs_state), Some(rt_powered_shape_waterlogged_state),
    Some(rt_facing_triggered_state), None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state),
    Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state),
    Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state),
    Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state),
    Some(rt_fence_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), None, Some(rt_waterlogged_state), Some(rt_level_waterlogged_state),
    Some(rt_trapdoor_state), None, None, None,
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), None, Some(rt_axis_state),
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    Some(rt_slab_state), Some(rt_stairs_state), Some(rt_wall_state), None,
    Some(rt_half_state), Some(rt_half_state), Some(rt_half_state), Some(rt_half_state),
    Some(rt_half_state), Some(rt_half_state), Some(rt_rotation_state), Some(rt_rotation_state),
    Some(rt_rotation_state), Some(rt_rotation_state), Some(rt_rotation_state), Some(rt_rotation_state),
    Some(rt_rotation_state), Some(rt_rotation_state), Some(rt_rotation_state), Some(rt_rotation_state),
    Some(rt_rotation_state), Some(rt_rotation_state), Some(rt_rotation_state), Some(rt_rotation_state),
    Some(rt_rotation_state), Some(rt_rotation_state), Some(rt_facing_state), Some(rt_facing_state),
    Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state),
    Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state),
    Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state),
    Some(rt_facing_state), Some(rt_facing_state), None, None,
    None, Some(rt_stairs_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), None, Some(rt_slab_state),
    None, None, None, Some(rt_fence_gate_state),
    Some(rt_fence_gate_state), Some(rt_fence_gate_state), Some(rt_fence_gate_state), Some(rt_fence_gate_state),
    Some(rt_fence_gate_state), Some(rt_fence_gate_state), Some(rt_fence_gate_state), Some(rt_fence_gate_state),
    Some(rt_fence_gate_state), Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state),
    Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state),
    Some(rt_fence_state), Some(rt_fence_state), Some(rt_fence_state), Some(rt_door_state),
    Some(rt_door_state), Some(rt_door_state), Some(rt_door_state), Some(rt_door_state),
    Some(rt_door_state), Some(rt_door_state), Some(rt_door_state), Some(rt_door_state),
    Some(rt_door_state), Some(rt_facing_state68), Some(rt_down_east_north_south_up_west_state), Some(rt_age_state69),
    None, Some(rt_slab_state), Some(rt_axis_state), Some(rt_stairs_state),
    None, Some(rt_age_state70), Some(rt_age_half_state), Some(rt_half_state),
    Some(rt_age_state51), None, None, Some(rt_conditional_facing_state),
    Some(rt_conditional_facing_state), Some(rt_age_state51), Some(rt_age_state51), None,
    None, None, Some(rt_axis_state), None,
    Some(rt_facing_powered_state72), Some(rt_facing_state68), Some(rt_facing_state68), Some(rt_facing_state68),
    Some(rt_facing_state68), Some(rt_facing_state68), Some(rt_facing_state68), Some(rt_facing_state68),
    Some(rt_facing_state68), Some(rt_facing_state68), Some(rt_facing_state68), Some(rt_facing_state68),
    Some(rt_facing_state68), Some(rt_facing_state68), Some(rt_facing_state68), Some(rt_facing_state68),
    Some(rt_facing_state68), Some(rt_facing_state68), Some(rt_facing_state), Some(rt_facing_state),
    Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state),
    Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state),
    Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state), Some(rt_facing_state),
    Some(rt_facing_state), Some(rt_facing_state), None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, Some(rt_age_state73), None,
    None, Some(rt_eggs_hatch_state), Some(rt_hatch_state), Some(rt_facing_hydration_waterlogged_state),
    None, None, None, None,
    None, None, None, None,
    None, None, Some(rt_waterlogged_state), Some(rt_waterlogged_state),
    Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state),
    Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state),
    Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state),
    Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state),
    Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_pickles_waterlogged_state), None, Some(rt_waterlogged_state), None,
    Some(rt_age_leaves_stage_state), None, None, None,
    Some(rt_drag_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_wall_state), Some(rt_wall_state), Some(rt_wall_state), Some(rt_wall_state),
    Some(rt_wall_state), Some(rt_wall_state), Some(rt_wall_state), Some(rt_wall_state),
    Some(rt_wall_state), Some(rt_wall_state), Some(rt_wall_state), Some(rt_wall_state),
    Some(rt_wall_state), Some(rt_bottom_distance_waterlogged_state), Some(rt_facing_state), Some(rt_facing_open_state),
    Some(rt_facing_lit_state), Some(rt_facing_lit_state), None, None,
    Some(rt_face_facing_state), Some(rt_facing_has_book_powered_state), None, Some(rt_facing_state),
    Some(rt_attachment_facing_powered_state), Some(rt_hanging_waterlogged_state), Some(rt_hanging_waterlogged_state), Some(rt_hanging_waterlogged_state),
    Some(rt_hanging_waterlogged_state), Some(rt_hanging_waterlogged_state), Some(rt_hanging_waterlogged_state), Some(rt_hanging_waterlogged_state),
    Some(rt_hanging_waterlogged_state), Some(rt_hanging_waterlogged_state), Some(rt_hanging_waterlogged_state), Some(rt_facing_lit_signal_fire_waterlogged_state),
    Some(rt_facing_lit_signal_fire_waterlogged_state), Some(rt_age_state51), Some(rt_axis_state), Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), None, None,
    None, None, None, Some(rt_axis_state),
    Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state), None,
    None, None, Some(rt_age_state73), None,
    Some(rt_age_state73), None, None, None,
    None, Some(rt_slab_state), Some(rt_slab_state), Some(rt_powered_state),
    Some(rt_powered_state), Some(rt_fence_state), Some(rt_fence_state), Some(rt_trapdoor_state),
    Some(rt_trapdoor_state), Some(rt_fence_gate_state), Some(rt_fence_gate_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_lever_state), Some(rt_lever_state), Some(rt_door_state),
    Some(rt_door_state), Some(rt_rotation_waterlogged_state), Some(rt_rotation_waterlogged_state), Some(rt_facing_waterlogged_state),
    Some(rt_facing_waterlogged_state), Some(rt_mode_state), Some(rt_orientation_state), Some(rt_mode_state89),
    None, Some(rt_level_state90), Some(rt_power_state), Some(rt_facing_honey_level_state),
    Some(rt_facing_honey_level_state), None, None, None,
    None, None, Some(rt_charges_state), None,
    None, None, None, None,
    None, Some(rt_stairs_state), Some(rt_wall_state), Some(rt_slab_state),
    None, None, None, None,
    Some(rt_slab_state), Some(rt_stairs_state), Some(rt_wall_state), None,
    Some(rt_stairs_state), Some(rt_slab_state), Some(rt_powered_state), Some(rt_lever_state),
    Some(rt_wall_state), None, None, None,
    Some(rt_candle_state), Some(rt_candle_state), Some(rt_candle_state), Some(rt_candle_state),
    Some(rt_candle_state), Some(rt_candle_state), Some(rt_candle_state), Some(rt_candle_state),
    Some(rt_candle_state), Some(rt_candle_state), Some(rt_candle_state), Some(rt_candle_state),
    Some(rt_candle_state), Some(rt_candle_state), Some(rt_candle_state), Some(rt_candle_state),
    Some(rt_candle_state), Some(rt_lit_state), Some(rt_lit_state), Some(rt_lit_state),
    Some(rt_lit_state), Some(rt_lit_state), Some(rt_lit_state), Some(rt_lit_state),
    Some(rt_lit_state), Some(rt_lit_state), Some(rt_lit_state), Some(rt_lit_state),
    Some(rt_lit_state), Some(rt_lit_state), Some(rt_lit_state), Some(rt_lit_state),
    Some(rt_lit_state), Some(rt_lit_state), None, Some(rt_facing_waterlogged_state94),
    None, Some(rt_facing_waterlogged_state94), Some(rt_facing_waterlogged_state94), Some(rt_facing_waterlogged_state94),
    Some(rt_facing_waterlogged_state94), None, Some(rt_slab_state), Some(rt_stairs_state),
    Some(rt_wall_state), None, Some(rt_slab_state), Some(rt_stairs_state),
    Some(rt_wall_state), None, None, Some(rt_slab_state),
    Some(rt_stairs_state), Some(rt_wall_state), None, None,
    Some(rt_potent_sulfur_state_state), Some(rt_slab_state), Some(rt_stairs_state), Some(rt_wall_state),
    None, Some(rt_slab_state), Some(rt_stairs_state), Some(rt_wall_state),
    None, Some(rt_slab_state), Some(rt_stairs_state), Some(rt_wall_state),
    None, None, Some(rt_slab_state), Some(rt_stairs_state),
    Some(rt_wall_state), None, Some(rt_slab_state), Some(rt_stairs_state),
    Some(rt_wall_state), None, Some(rt_slab_state), Some(rt_stairs_state),
    Some(rt_wall_state), None, None, Some(rt_axis_state),
    Some(rt_slab_state), Some(rt_stairs_state), Some(rt_wall_state), None,
    Some(rt_slab_state), Some(rt_stairs_state), Some(rt_wall_state), None,
    Some(rt_slab_state), Some(rt_stairs_state), Some(rt_wall_state), None,
    None, Some(rt_power_sculk_sensor_phase_waterlogged_state), Some(rt_facing_power_sculk_sensor_phase_waterlogged_state), None,
    Some(rt_down_east_north_south_up_waterlogged_west_state), Some(rt_bloom_state), Some(rt_can_summon_shrieking_waterlogged_state), None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, None, None,
    None, None, Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_stairs_state),
    Some(rt_stairs_state), Some(rt_stairs_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state), Some(rt_slab_state),
    Some(rt_slab_state), Some(rt_slab_state), Some(rt_door_state), Some(rt_door_state),
    Some(rt_door_state), Some(rt_door_state), Some(rt_door_state), Some(rt_door_state),
    Some(rt_door_state), Some(rt_door_state), Some(rt_trapdoor_state), Some(rt_trapdoor_state),
    Some(rt_trapdoor_state), Some(rt_trapdoor_state), Some(rt_trapdoor_state), Some(rt_trapdoor_state),
    Some(rt_trapdoor_state), Some(rt_trapdoor_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state),
    Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_waterlogged_state),
    Some(rt_waterlogged_state), Some(rt_waterlogged_state), Some(rt_redstone_torch_state), Some(rt_redstone_torch_state),
    Some(rt_redstone_torch_state), Some(rt_redstone_torch_state), Some(rt_redstone_torch_state), Some(rt_redstone_torch_state),
    Some(rt_redstone_torch_state), Some(rt_redstone_torch_state), Some(rt_facing_type_waterlogged_state), Some(rt_facing_type_waterlogged_state),
    Some(rt_facing_type_waterlogged_state), Some(rt_facing_type_waterlogged_state), Some(rt_facing_type_waterlogged_state), Some(rt_facing_type_waterlogged_state),
    Some(rt_facing_type_waterlogged_state), Some(rt_facing_type_waterlogged_state), Some(rt_copper_golem_pose_facing_waterlogged_state), Some(rt_copper_golem_pose_facing_waterlogged_state),
    Some(rt_copper_golem_pose_facing_waterlogged_state), Some(rt_copper_golem_pose_facing_waterlogged_state), Some(rt_copper_golem_pose_facing_waterlogged_state), Some(rt_copper_golem_pose_facing_waterlogged_state),
    Some(rt_copper_golem_pose_facing_waterlogged_state), Some(rt_copper_golem_pose_facing_waterlogged_state), Some(rt_facing_powered_waterlogged_state), Some(rt_facing_powered_waterlogged_state),
    Some(rt_facing_powered_waterlogged_state), Some(rt_facing_powered_waterlogged_state), Some(rt_facing_powered_waterlogged_state), Some(rt_facing_powered_waterlogged_state),
    Some(rt_facing_powered_waterlogged_state), Some(rt_facing_powered_waterlogged_state), None, Some(rt_attached_thickness_vertical_direction_waterlogged_state),
    Some(rt_thickness_vertical_direction_waterlogged_state), Some(rt_thickness_vertical_direction_waterlogged_state), Some(rt_age_berries_state), Some(rt_berries_state),
    None, None, None, None,
    Some(rt_facing_flower_amount_state), Some(rt_facing_flower_amount_state), Some(rt_facing_segment_amount_state), None,
    Some(rt_facing_tilt_waterlogged_state), Some(rt_facing_waterlogged_state), Some(rt_facing_half_waterlogged_state), Some(rt_waterlogged_state),
    None, None, Some(rt_axis_state), None,
    Some(rt_stairs_state), Some(rt_slab_state), Some(rt_wall_state), None,
    Some(rt_stairs_state), Some(rt_slab_state), Some(rt_wall_state), None,
    Some(rt_stairs_state), Some(rt_slab_state), Some(rt_wall_state), None,
    Some(rt_stairs_state), Some(rt_slab_state), Some(rt_wall_state), None,
    None, None, Some(rt_axis_state), None,
    None, None, None, None,
    None, Some(rt_axis_state), Some(rt_axis_state), Some(rt_axis_state),
    None, None, Some(rt_cracked_facing_waterlogged_state), Some(rt_crafting_orientation_triggered_state),
    Some(rt_ominous_trial_spawner_state_state), Some(rt_facing_ominous_vault_state_state), Some(rt_waterlogged_state), None,
    Some(rt_bottom_east_north_south_west_state), Some(rt_tip_state), None, None,
    None, None, None,
];

/// Verifies `from_id`/`to_id` of every generated typed state struct against all registry states.
pub fn verify_all_typed_states() -> Result<usize, (u32, u32, &'static str)> {
    let mut checked = 0usize;
    for id in 0..STATE_COUNT as u32 {
        let kind = kind_of(id);
        if let Some(f) = FAMILY_ROUNDTRIP[kind as usize] {
            let back = f(id);
            if back != id { return Err((id, back, kind.as_str())); }
            checked += 1;
        }
    }
    Ok(checked)
}
