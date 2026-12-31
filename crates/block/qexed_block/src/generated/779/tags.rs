// GENERATED FILE — DO NOT EDIT.
// Regenerate with: python crates/block/qexed_block/tools/gen_blocks.py --apply
// Sources: registry_779.gz + joined-26.4.1.jar (protocol 779).

#![allow(clippy::large_const_arrays)]

use super::registry::*;

/// Const binary search over sorted tag member arrays.
pub const fn contains_sorted(list: &[u16], value: u16) -> bool {
    let mut lo = 0usize;
    let mut hi = list.len();
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if list[mid] < value { lo = mid + 1; } else if list[mid] > value { hi = mid; } else { return true; }
    }
    false
}

pub const fn tag_contains(list: &[u16], kind: BlockKind) -> bool {
    contains_sorted(list, kind as u16)
}

/// `minecraft:tags/block/air.json` expanded to block kind IDs.
pub const TAG_AIR: [u16; 3] = [
    0, 894, 895,
];
pub const fn is_air(kind: BlockKind) -> bool { tag_contains(&TAG_AIR, kind) }

/// `minecraft:tags/block/all_hanging_signs.json` expanded to block kind IDs.
pub const TAG_ALL_HANGING_SIGNS: [u16; 26] = [
    280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292, 293, 294, 295,
    296, 297, 298, 299, 300, 301, 302, 303, 304, 305,
];
pub const fn is_all_hanging_signs(kind: BlockKind) -> bool { tag_contains(&TAG_ALL_HANGING_SIGNS, kind) }

/// `minecraft:tags/block/all_signs.json` expanded to block kind IDs.
pub const TAG_ALL_SIGNS: [u16; 52] = [
    254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 269, 270, 271, 272, 273,
    274, 275, 276, 277, 278, 279, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289,
    290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300, 301, 302, 303, 304, 305,
    1001, 1002, 1003, 1004,
];
pub const fn is_all_signs(kind: BlockKind) -> bool { tag_contains(&TAG_ALL_SIGNS, kind) }

/// `minecraft:tags/block/banners.json` expanded to block kind IDs.
pub const TAG_BANNERS: [u16; 32] = [
    626, 627, 628, 629, 630, 631, 632, 633, 634, 635, 636, 637, 638, 639, 640, 641,
    642, 643, 644, 645, 646, 647, 648, 649, 650, 651, 652, 653, 654, 655, 656, 657,
];
pub const fn is_banners(kind: BlockKind) -> bool { tag_contains(&TAG_BANNERS, kind) }

/// `minecraft:tags/block/beds.json` expanded to block kind IDs.
pub const TAG_BEDS: [u16; 16] = [
    119, 120, 121, 122, 123, 124, 125, 126, 127, 128, 129, 130, 131, 132, 133, 134,
];
pub const fn is_beds(kind: BlockKind) -> bool { tag_contains(&TAG_BEDS, kind) }

/// `minecraft:tags/block/buttons.json` expanded to block kind IDs.
pub const TAG_BUTTONS: [u16; 15] = [
    324, 499, 500, 501, 502, 503, 504, 505, 506, 507, 508, 509, 997, 998, 1039,
];
pub const fn is_buttons(kind: BlockKind) -> bool { tag_contains(&TAG_BUTTONS, kind) }

/// `minecraft:tags/block/candle_cakes.json` expanded to block kind IDs.
pub const TAG_CANDLE_CAKES: [u16; 17] = [
    1061, 1062, 1063, 1064, 1065, 1066, 1067, 1068, 1069, 1070, 1071, 1072, 1073, 1074, 1075, 1076,
    1077,
];
pub const fn is_candle_cakes(kind: BlockKind) -> bool { tag_contains(&TAG_CANDLE_CAKES, kind) }

/// `minecraft:tags/block/candles.json` expanded to block kind IDs.
pub const TAG_CANDLES: [u16; 17] = [
    1044, 1045, 1046, 1047, 1048, 1049, 1050, 1051, 1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059,
    1060,
];
pub const fn is_candles(kind: BlockKind) -> bool { tag_contains(&TAG_CANDLES, kind) }

/// `minecraft:tags/block/climbable.json` expanded to block kind IDs.
pub const TAG_CLIMBABLE: [u16; 9] = [
    266, 420, 937, 978, 979, 980, 981, 1250, 1251,
];
pub const fn is_climbable(kind: BlockKind) -> bool { tag_contains(&TAG_CLIMBABLE, kind) }

/// `minecraft:tags/block/concrete.json` expanded to block kind IDs.
pub const TAG_CONCRETE: [u16; 16] = [
    778, 779, 780, 781, 782, 783, 784, 785, 786, 787, 788, 789, 790, 791, 792, 793,
];
pub const fn is_concrete(kind: BlockKind) -> bool { tag_contains(&TAG_CONCRETE, kind) }

/// `minecraft:tags/block/copper.json` expanded to block kind IDs.
pub const TAG_COPPER: [u16; 8] = [
    1148, 1149, 1150, 1151, 1152, 1153, 1154, 1155,
];
pub const fn is_copper(kind: BlockKind) -> bool { tag_contains(&TAG_COPPER, kind) }

/// `minecraft:tags/block/crops.json` expanded to block kind IDs.
pub const TAG_CROPS: [u16; 8] = [
    251, 418, 419, 497, 498, 729, 730, 732,
];
pub const fn is_crops(kind: BlockKind) -> bool { tag_contains(&TAG_CROPS, kind) }

/// `minecraft:tags/block/doors.json` expanded to block kind IDs.
pub const TAG_DOORS: [u16; 22] = [
    265, 308, 711, 712, 713, 714, 715, 716, 717, 718, 719, 720, 999, 1000, 1190, 1191,
    1192, 1193, 1194, 1195, 1196, 1197,
];
pub const fn is_doors(kind: BlockKind) -> bool { tag_contains(&TAG_DOORS, kind) }

/// `minecraft:tags/block/fence_gates.json` expanded to block kind IDs.
pub const TAG_FENCE_GATES: [u16; 13] = [
    423, 691, 692, 693, 694, 695, 696, 697, 698, 699, 700, 993, 994,
];
pub const fn is_fence_gates(kind: BlockKind) -> bool { tag_contains(&TAG_FENCE_GATES, kind) }

/// `minecraft:tags/block/fences.json` expanded to block kind IDs.
pub const TAG_FENCES: [u16; 14] = [
    337, 436, 701, 702, 703, 704, 705, 706, 707, 708, 709, 710, 989, 990,
];
pub const fn is_fences(kind: BlockKind) -> bool { tag_contains(&TAG_FENCES, kind) }

/// `minecraft:tags/block/flowers.json` expanded to block kind IDs.
pub const TAG_FLOWERS: [u16; 31] = [
    34, 99, 107, 200, 201, 202, 203, 204, 205, 206, 207, 208, 209, 210, 211, 212,
    213, 214, 333, 620, 621, 622, 623, 723, 731, 1252, 1254, 1256, 1257, 1306, 1307,
];
pub const fn is_flowers(kind: BlockKind) -> bool { tag_contains(&TAG_FLOWERS, kind) }

/// `minecraft:tags/block/impermeable.json` expanded to block kind IDs.
pub const TAG_IMPERMEABLE: [u16; 19] = [
    110, 353, 354, 355, 356, 357, 358, 359, 360, 361, 362, 363, 364, 365, 366, 367,
    368, 582, 1139,
];
pub const fn is_impermeable(kind: BlockKind) -> bool { tag_contains(&TAG_IMPERMEABLE, kind) }

/// `minecraft:tags/block/incorrect_for_diamond_tool.json` expanded to block kind IDs.
pub const TAG_INCORRECT_FOR_DIAMOND_TOOL: [u16; 0] = [
];
pub const fn is_incorrect_for_diamond_tool(kind: BlockKind) -> bool { tag_contains(&TAG_INCORRECT_FOR_DIAMOND_TOOL, kind) }

/// `minecraft:tags/block/incorrect_for_gold_tool.json` expanded to block kind IDs.
pub const TAG_INCORRECT_FOR_GOLD_TOOL: [u16; 108] = [
    44, 45, 46, 47, 111, 112, 113, 217, 218, 237, 247, 248, 249, 320, 321, 453,
    454, 458, 1015, 1016, 1017, 1018, 1148, 1149, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157,
    1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173,
    1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189,
    1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208, 1209, 1210, 1211, 1212, 1213,
    1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 1222, 1223, 1224, 1225, 1226, 1227, 1228, 1229,
    1238, 1239, 1240, 1241, 1242, 1243, 1244, 1245, 1288, 1289, 1290, 1299,
];
pub const fn is_incorrect_for_gold_tool(kind: BlockKind) -> bool { tag_contains(&TAG_INCORRECT_FOR_GOLD_TOOL, kind) }

/// `minecraft:tags/block/incorrect_for_iron_tool.json` expanded to block kind IDs.
pub const TAG_INCORRECT_FOR_IRON_TOOL: [u16; 5] = [
    237, 1015, 1016, 1017, 1018,
];
pub const fn is_incorrect_for_iron_tool(kind: BlockKind) -> bool { tag_contains(&TAG_INCORRECT_FOR_IRON_TOOL, kind) }

/// `minecraft:tags/block/incorrect_for_netherite_tool.json` expanded to block kind IDs.
pub const TAG_INCORRECT_FOR_NETHERITE_TOOL: [u16; 0] = [
];
pub const fn is_incorrect_for_netherite_tool(kind: BlockKind) -> bool { tag_contains(&TAG_INCORRECT_FOR_NETHERITE_TOOL, kind) }

/// `minecraft:tags/block/incorrect_for_stone_tool.json` expanded to block kind IDs.
pub const TAG_INCORRECT_FOR_STONE_TOOL: [u16; 17] = [
    44, 45, 217, 237, 247, 248, 249, 320, 321, 453, 454, 458, 1015, 1016, 1017, 1018,
    1290,
];
pub const fn is_incorrect_for_stone_tool(kind: BlockKind) -> bool { tag_contains(&TAG_INCORRECT_FOR_STONE_TOOL, kind) }

/// `minecraft:tags/block/incorrect_for_wooden_tool.json` expanded to block kind IDs.
pub const TAG_INCORRECT_FOR_WOODEN_TOOL: [u16; 108] = [
    44, 45, 46, 47, 111, 112, 113, 217, 218, 237, 247, 248, 249, 320, 321, 453,
    454, 458, 1015, 1016, 1017, 1018, 1148, 1149, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157,
    1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173,
    1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189,
    1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208, 1209, 1210, 1211, 1212, 1213,
    1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 1222, 1223, 1224, 1225, 1226, 1227, 1228, 1229,
    1238, 1239, 1240, 1241, 1242, 1243, 1244, 1245, 1288, 1289, 1290, 1299,
];
pub const fn is_incorrect_for_wooden_tool(kind: BlockKind) -> bool { tag_contains(&TAG_INCORRECT_FOR_WOODEN_TOOL, kind) }

/// `minecraft:tags/block/leaves.json` expanded to block kind IDs.
pub const TAG_LEAVES: [u16; 14] = [
    94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107,
];
pub const fn is_leaves(kind: BlockKind) -> bool { tag_contains(&TAG_LEAVES, kind) }

/// `minecraft:tags/block/logs.json` expanded to block kind IDs.
pub const TAG_LOGS: [u16; 48] = [
    20, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 64, 65, 66, 67, 68,
    69, 70, 71, 72, 73, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85,
    86, 87, 88, 89, 90, 91, 92, 93, 962, 963, 964, 965, 971, 972, 973, 974,
];
pub const fn is_logs(kind: BlockKind) -> bool { tag_contains(&TAG_LOGS, kind) }

/// `minecraft:tags/block/mineable/axe.json` expanded to block kind IDs.
pub const TAG_MINEABLE_AXE: [u16; 304] = [
    13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 51, 52, 53,
    54, 55, 56, 57, 58, 59, 60, 61, 63, 64, 65, 66, 67, 68, 69, 70,
    71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81, 82, 83, 84, 85, 86,
    87, 88, 89, 90, 91, 92, 93, 118, 221, 222, 223, 224, 225, 226, 227, 228,
    229, 230, 231, 232, 233, 234, 235, 243, 244, 245, 250, 254, 255, 256, 257, 258,
    259, 260, 261, 262, 263, 264, 265, 266, 269, 270, 271, 272, 273, 274, 275, 276,
    277, 278, 279, 280, 281, 282, 283, 284, 285, 286, 287, 288, 289, 290, 291, 292,
    293, 294, 295, 296, 297, 298, 299, 300, 301, 302, 303, 304, 305, 309, 310, 311,
    312, 313, 314, 315, 316, 317, 318, 319, 336, 337, 349, 350, 369, 370, 371, 372,
    373, 374, 375, 376, 377, 378, 379, 392, 393, 394, 414, 415, 420, 421, 423, 450,
    459, 460, 461, 499, 500, 501, 502, 503, 504, 505, 506, 507, 508, 509, 527, 531,
    573, 574, 575, 576, 577, 578, 579, 580, 626, 627, 628, 629, 630, 631, 632, 633,
    634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644, 645, 646, 647, 648, 649,
    650, 651, 652, 653, 654, 655, 656, 657, 662, 663, 664, 665, 666, 667, 668, 669,
    670, 671, 672, 673, 691, 692, 693, 694, 695, 696, 697, 698, 699, 700, 701, 702,
    703, 704, 705, 706, 707, 708, 709, 710, 711, 712, 713, 714, 715, 716, 717, 718,
    719, 720, 722, 723, 892, 938, 939, 942, 943, 945, 946, 959, 960, 962, 963, 964,
    965, 971, 972, 973, 974, 983, 984, 985, 986, 987, 988, 989, 990, 991, 992, 993,
    994, 995, 996, 997, 998, 999, 1000, 1001, 1002, 1003, 1004, 1009, 1011, 1012, 1260, 1261,
];
pub const fn is_mineable_axe(kind: BlockKind) -> bool { tag_contains(&TAG_MINEABLE_AXE, kind) }

/// `minecraft:tags/block/mineable/hoe.json` expanded to block kind IDs.
pub const TAG_MINEABLE_HOE: [u16; 33] = [
    94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107, 108, 109,
    135, 595, 740, 844, 968, 977, 1010, 1141, 1142, 1143, 1144, 1145, 1146, 1255, 1259, 1303,
    1304,
];
pub const fn is_mineable_hoe(kind: BlockKind) -> bool { tag_contains(&TAG_MINEABLE_HOE, kind) }

/// `minecraft:tags/block/mineable/pickaxe.json` expanded to block kind IDs.
pub const TAG_MINEABLE_PICKAXE: [u16; 563] = [
    1, 2, 3, 4, 5, 6, 7, 12, 44, 45, 46, 47, 48, 49, 50, 111,
    112, 113, 114, 115, 116, 117, 136, 137, 138, 149, 150, 217, 218, 219, 236, 237,
    242, 247, 248, 249, 253, 267, 268, 307, 308, 320, 321, 324, 326, 338, 341, 342,
    380, 381, 382, 383, 384, 385, 386, 387, 388, 389, 390, 391, 395, 396, 397, 398,
    399, 400, 401, 402, 403, 404, 405, 406, 407, 408, 409, 410, 411, 412, 424, 425,
    426, 430, 431, 432, 433, 434, 435, 436, 437, 439, 440, 441, 442, 443, 444, 447,
    452, 453, 454, 455, 458, 464, 465, 524, 525, 526, 528, 529, 532, 533, 534, 535,
    536, 537, 538, 539, 540, 541, 542, 543, 544, 545, 546, 547, 548, 549, 550, 551,
    552, 553, 554, 555, 556, 584, 585, 586, 587, 588, 589, 590, 591, 592, 593, 612,
    613, 614, 615, 616, 617, 618, 619, 658, 659, 660, 661, 674, 675, 676, 677, 678,
    679, 680, 681, 682, 683, 684, 685, 686, 687, 688, 689, 690, 724, 725, 726, 727,
    728, 738, 739, 741, 742, 744, 745, 746, 747, 748, 749, 750, 751, 752, 753, 754,
    755, 756, 757, 758, 759, 760, 761, 762, 763, 764, 765, 766, 767, 768, 769, 770,
    771, 772, 773, 774, 775, 776, 777, 778, 779, 780, 781, 782, 783, 784, 785, 786,
    787, 788, 789, 790, 791, 792, 793, 794, 795, 796, 797, 798, 799, 800, 801, 802,
    803, 804, 805, 806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 816, 817, 818,
    819, 820, 821, 822, 823, 824, 825, 848, 849, 850, 851, 852, 853, 854, 855, 856,
    857, 858, 859, 860, 861, 862, 868, 869, 870, 871, 872, 878, 879, 880, 881, 882,
    889, 890, 897, 898, 899, 900, 901, 902, 903, 904, 905, 906, 907, 908, 909, 910,
    911, 912, 913, 914, 915, 916, 917, 918, 919, 920, 921, 922, 923, 924, 925, 926,
    927, 928, 929, 930, 931, 932, 933, 934, 935, 936, 940, 941, 944, 947, 948, 949,
    950, 951, 952, 953, 954, 955, 956, 957, 958, 966, 975, 1015, 1016, 1017, 1018, 1023,
    1024, 1025, 1026, 1027, 1028, 1029, 1030, 1031, 1032, 1033, 1034, 1035, 1036, 1037, 1038, 1039,
    1040, 1041, 1042, 1043, 1078, 1079, 1080, 1081, 1082, 1083, 1084, 1085, 1086, 1087, 1088, 1089,
    1090, 1091, 1092, 1093, 1094, 1095, 1096, 1097, 1098, 1099, 1100, 1101, 1102, 1103, 1104, 1105,
    1106, 1107, 1108, 1109, 1110, 1111, 1112, 1113, 1114, 1115, 1116, 1117, 1118, 1119, 1120, 1121,
    1122, 1123, 1124, 1125, 1126, 1127, 1128, 1129, 1130, 1131, 1132, 1133, 1134, 1135, 1136, 1137,
    1138, 1147, 1148, 1149, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157, 1158, 1159, 1160, 1161,
    1162, 1163, 1164, 1165, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173, 1174, 1175, 1176, 1177,
    1178, 1179, 1180, 1181, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189, 1190, 1191, 1192, 1193,
    1194, 1195, 1196, 1197, 1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208, 1209,
    1210, 1211, 1212, 1213, 1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 1222, 1223, 1224, 1225,
    1226, 1227, 1228, 1229, 1230, 1231, 1232, 1233, 1234, 1235, 1236, 1237, 1238, 1239, 1240, 1241,
    1242, 1243, 1244, 1245, 1246, 1247, 1248, 1249, 1266, 1267, 1268, 1269, 1270, 1271, 1272, 1273,
    1274, 1275, 1276, 1277, 1278, 1279, 1280, 1281, 1282, 1283, 1284, 1285, 1286, 1287, 1288, 1289,
    1290, 1299, 1302,
];
pub const fn is_mineable_pickaxe(kind: BlockKind) -> bool { tag_contains(&TAG_MINEABLE_PICKAXE, kind) }

/// `minecraft:tags/block/mineable/shovel.json` expanded to block kind IDs.
pub const TAG_MINEABLE_SHOVEL: [u16; 40] = [
    8, 9, 10, 11, 39, 40, 41, 42, 43, 62, 252, 325, 327, 328, 329, 330,
    331, 334, 339, 340, 427, 733, 826, 827, 828, 829, 830, 831, 832, 833, 834, 835,
    836, 837, 838, 839, 840, 841, 1264, 1265,
];
pub const fn is_mineable_shovel(kind: BlockKind) -> bool { tag_contains(&TAG_MINEABLE_SHOVEL, kind) }

/// `minecraft:tags/block/needs_diamond_tool.json` expanded to block kind IDs.
pub const TAG_NEEDS_DIAMOND_TOOL: [u16; 5] = [
    237, 1015, 1016, 1017, 1018,
];
pub const fn is_needs_diamond_tool(kind: BlockKind) -> bool { tag_contains(&TAG_NEEDS_DIAMOND_TOOL, kind) }

/// `minecraft:tags/block/needs_iron_tool.json` expanded to block kind IDs.
pub const TAG_NEEDS_IRON_TOOL: [u16; 12] = [
    44, 45, 217, 247, 248, 249, 320, 321, 453, 454, 458, 1290,
];
pub const fn is_needs_iron_tool(kind: BlockKind) -> bool { tag_contains(&TAG_NEEDS_IRON_TOOL, kind) }

/// `minecraft:tags/block/needs_stone_tool.json` expanded to block kind IDs.
pub const TAG_NEEDS_STONE_TOOL: [u16; 91] = [
    46, 47, 111, 112, 113, 218, 1148, 1149, 1150, 1151, 1152, 1153, 1154, 1155, 1156, 1157,
    1158, 1159, 1160, 1161, 1162, 1163, 1164, 1165, 1166, 1167, 1168, 1169, 1170, 1171, 1172, 1173,
    1174, 1175, 1176, 1177, 1178, 1179, 1180, 1181, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189,
    1198, 1199, 1200, 1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208, 1209, 1210, 1211, 1212, 1213,
    1214, 1215, 1216, 1217, 1218, 1219, 1220, 1221, 1222, 1223, 1224, 1225, 1226, 1227, 1228, 1229,
    1238, 1239, 1240, 1241, 1242, 1243, 1244, 1245, 1288, 1289, 1299,
];
pub const fn is_needs_stone_tool(kind: BlockKind) -> bool { tag_contains(&TAG_NEEDS_STONE_TOOL, kind) }

/// `minecraft:tags/block/pressure_plates.json` expanded to block kind IDs.
pub const TAG_PRESSURE_PLATES: [u16; 17] = [
    307, 309, 310, 311, 312, 313, 314, 315, 316, 317, 318, 319, 528, 529, 987, 988,
    1038,
];
pub const fn is_pressure_plates(kind: BlockKind) -> bool { tag_contains(&TAG_PRESSURE_PLATES, kind) }

/// `minecraft:tags/block/rails.json` expanded to block kind IDs.
pub const TAG_RAILS: [u16; 4] = [
    136, 137, 267, 539,
];
pub const fn is_rails(kind: BlockKind) -> bool { tag_contains(&TAG_RAILS, kind) }

/// `minecraft:tags/block/replaceable.json` expanded to block kind IDs.
pub const TAG_REPLACEABLE: [u16; 30] = [
    0, 37, 38, 140, 141, 142, 143, 144, 145, 146, 147, 148, 240, 241, 325, 420,
    421, 422, 583, 624, 625, 743, 894, 895, 896, 969, 970, 982, 1258, 1263,
];
pub const fn is_replaceable(kind: BlockKind) -> bool { tag_contains(&TAG_REPLACEABLE, kind) }

/// `minecraft:tags/block/sand.json` expanded to block kind IDs.
pub const TAG_SAND: [u16; 3] = [
    39, 40, 41,
];
pub const fn is_sand(kind: BlockKind) -> bool { tag_contains(&TAG_SAND, kind) }

/// `minecraft:tags/block/signs.json` expanded to block kind IDs.
pub const TAG_SIGNS: [u16; 26] = [
    254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 269, 270, 271, 272, 273,
    274, 275, 276, 277, 278, 279, 1001, 1002, 1003, 1004,
];
pub const fn is_signs(kind: BlockKind) -> bool { tag_contains(&TAG_SIGNS, kind) }

/// `minecraft:tags/block/skulls.json` expanded to block kind IDs.
pub const TAG_SKULLS: [u16; 7] = [
    510, 512, 514, 516, 518, 520, 522,
];
pub const fn is_skulls(kind: BlockKind) -> bool { tag_contains(&TAG_SKULLS, kind) }

/// `minecraft:tags/block/slabs.json` expanded to block kind IDs.
pub const TAG_SLABS: [u16; 106] = [
    183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196, 197, 198,
    329, 432, 591, 592, 593, 616, 662, 663, 664, 665, 666, 667, 668, 669, 670, 671,
    672, 673, 674, 675, 676, 677, 678, 679, 680, 681, 682, 683, 684, 685, 687, 725,
    810, 811, 812, 813, 814, 815, 816, 817, 818, 819, 820, 821, 822, 823, 824, 825,
    911, 912, 913, 914, 915, 916, 917, 918, 919, 920, 921, 922, 923, 985, 986, 1027,
    1032, 1037, 1086, 1090, 1095, 1101, 1105, 1109, 1114, 1118, 1122, 1128, 1132, 1136, 1182, 1183,
    1184, 1185, 1186, 1187, 1188, 1189, 1269, 1273, 1277, 1281,
];
pub const fn is_slabs(kind: BlockKind) -> bool { tag_contains(&TAG_SLABS, kind) }

/// `minecraft:tags/block/small_flowers.json` expanded to block kind IDs.
pub const TAG_SMALL_FLOWERS: [u16; 17] = [
    200, 201, 202, 203, 204, 205, 206, 207, 208, 209, 210, 211, 212, 213, 214, 1306,
    1307,
];
pub const fn is_small_flowers(kind: BlockKind) -> bool { tag_contains(&TAG_SMALL_FLOWERS, kind) }

/// `minecraft:tags/block/stairs.json` expanded to block kind IDs.
pub const TAG_STAIRS: [u16; 102] = [
    167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180, 181, 182,
    244, 268, 330, 424, 425, 426, 431, 437, 452, 459, 460, 461, 538, 573, 574, 575,
    576, 577, 578, 579, 580, 588, 589, 590, 617, 661, 727, 794, 795, 796, 797, 798,
    799, 800, 801, 802, 803, 804, 805, 806, 807, 808, 809, 897, 898, 899, 900, 901,
    902, 903, 904, 905, 906, 907, 908, 909, 910, 995, 996, 1025, 1033, 1036, 1087, 1091,
    1096, 1102, 1106, 1110, 1115, 1119, 1123, 1129, 1133, 1137, 1174, 1175, 1176, 1177, 1178, 1179,
    1180, 1181, 1268, 1272, 1276, 1280,
];
pub const fn is_stairs(kind: BlockKind) -> bool { tag_contains(&TAG_STAIRS, kind) }

/// `minecraft:tags/block/standing_signs.json` expanded to block kind IDs.
pub const TAG_STANDING_SIGNS: [u16; 13] = [
    254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 1001, 1002,
];
pub const fn is_standing_signs(kind: BlockKind) -> bool { tag_contains(&TAG_STANDING_SIGNS, kind) }

/// `minecraft:tags/block/stone_buttons.json` expanded to block kind IDs.
pub const TAG_STONE_BUTTONS: [u16; 2] = [
    324, 1039,
];
pub const fn is_stone_buttons(kind: BlockKind) -> bool { tag_contains(&TAG_STONE_BUTTONS, kind) }

/// `minecraft:tags/block/stone_pressure_plates.json` expanded to block kind IDs.
pub const TAG_STONE_PRESSURE_PLATES: [u16; 2] = [
    307, 1038,
];
pub const fn is_stone_pressure_plates(kind: BlockKind) -> bool { tag_contains(&TAG_STONE_PRESSURE_PLATES, kind) }

/// `minecraft:tags/block/trapdoors.json` expanded to block kind IDs.
pub const TAG_TRAPDOORS: [u16; 22] = [
    369, 370, 371, 372, 373, 374, 375, 376, 377, 378, 379, 584, 991, 992, 1198, 1199,
    1200, 1201, 1202, 1203, 1204, 1205,
];
pub const fn is_trapdoors(kind: BlockKind) -> bool { tag_contains(&TAG_TRAPDOORS, kind) }

/// `minecraft:tags/block/wall_post_override.json` expanded to block kind IDs.
pub const TAG_WALL_POST_OVERRIDE: [u16; 83] = [
    215, 216, 238, 254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 269, 270,
    271, 272, 273, 274, 275, 276, 277, 278, 279, 307, 309, 310, 311, 312, 313, 314,
    315, 316, 317, 318, 319, 322, 333, 343, 345, 457, 528, 529, 626, 627, 628, 629,
    630, 631, 632, 633, 634, 635, 636, 637, 638, 639, 640, 641, 642, 643, 644, 645,
    646, 647, 648, 649, 650, 651, 652, 653, 654, 655, 656, 657, 987, 988, 1001, 1002,
    1003, 1004, 1038,
];
pub const fn is_wall_post_override(kind: BlockKind) -> bool { tag_contains(&TAG_WALL_POST_OVERRIDE, kind) }

/// `minecraft:tags/block/wall_side_shape_override.json` expanded to block kind IDs.
pub const TAG_WALL_SIDE_SHAPE_OVERRIDE: [u16; 1] = [
    1013,
];
pub const fn is_wall_side_shape_override(kind: BlockKind) -> bool { tag_contains(&TAG_WALL_SIDE_SHAPE_OVERRIDE, kind) }

/// `minecraft:tags/block/wall_signs.json` expanded to block kind IDs.
pub const TAG_WALL_SIGNS: [u16; 13] = [
    269, 270, 271, 272, 273, 274, 275, 276, 277, 278, 279, 1003, 1004,
];
pub const fn is_wall_signs(kind: BlockKind) -> bool { tag_contains(&TAG_WALL_SIGNS, kind) }

/// `minecraft:tags/block/walls.json` expanded to block kind IDs.
pub const TAG_WALLS: [u16; 37] = [
    331, 433, 464, 465, 618, 924, 925, 926, 927, 928, 929, 930, 931, 932, 933, 934,
    935, 936, 1026, 1034, 1040, 1088, 1092, 1097, 1103, 1107, 1111, 1116, 1120, 1124, 1130, 1134,
    1138, 1270, 1274, 1278, 1282,
];
pub const fn is_walls(kind: BlockKind) -> bool { tag_contains(&TAG_WALLS, kind) }

/// `minecraft:tags/block/wooden_buttons.json` expanded to block kind IDs.
pub const TAG_WOODEN_BUTTONS: [u16; 13] = [
    499, 500, 501, 502, 503, 504, 505, 506, 507, 508, 509, 997, 998,
];
pub const fn is_wooden_buttons(kind: BlockKind) -> bool { tag_contains(&TAG_WOODEN_BUTTONS, kind) }

/// `minecraft:tags/block/wooden_doors.json` expanded to block kind IDs.
pub const TAG_WOODEN_DOORS: [u16; 13] = [
    265, 711, 712, 713, 714, 715, 716, 717, 718, 719, 720, 999, 1000,
];
pub const fn is_wooden_doors(kind: BlockKind) -> bool { tag_contains(&TAG_WOODEN_DOORS, kind) }

/// `minecraft:tags/block/wooden_fences.json` expanded to block kind IDs.
pub const TAG_WOODEN_FENCES: [u16; 13] = [
    337, 701, 702, 703, 704, 705, 706, 707, 708, 709, 710, 989, 990,
];
pub const fn is_wooden_fences(kind: BlockKind) -> bool { tag_contains(&TAG_WOODEN_FENCES, kind) }

/// `minecraft:tags/block/wooden_pressure_plates.json` expanded to block kind IDs.
pub const TAG_WOODEN_PRESSURE_PLATES: [u16; 13] = [
    309, 310, 311, 312, 313, 314, 315, 316, 317, 318, 319, 987, 988,
];
pub const fn is_wooden_pressure_plates(kind: BlockKind) -> bool { tag_contains(&TAG_WOODEN_PRESSURE_PLATES, kind) }

/// `minecraft:tags/block/wooden_trapdoors.json` expanded to block kind IDs.
pub const TAG_WOODEN_TRAPDOORS: [u16; 13] = [
    369, 370, 371, 372, 373, 374, 375, 376, 377, 378, 379, 991, 992,
];
pub const fn is_wooden_trapdoors(kind: BlockKind) -> bool { tag_contains(&TAG_WOODEN_TRAPDOORS, kind) }

/// `minecraft:tags/block/wool.json` expanded to block kind IDs.
pub const TAG_WOOL: [u16; 16] = [
    151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166,
];
pub const fn is_wool(kind: BlockKind) -> bool { tag_contains(&TAG_WOOL, kind) }

/// `minecraft:tags/block/wool_carpets.json` expanded to block kind IDs.
pub const TAG_WOOL_CARPETS: [u16; 16] = [
    596, 597, 598, 599, 600, 601, 602, 603, 604, 605, 606, 607, 608, 609, 610, 611,
];
pub const fn is_wool_carpets(kind: BlockKind) -> bool { tag_contains(&TAG_WOOL_CARPETS, kind) }

/// Blocks that expose the `waterlogged` property in 26.4.1.
pub const TAG_WATERLOGGABLE: [u16; 522] = [
    34, 61, 94, 95, 96, 97, 98, 99, 100, 101, 102, 103, 104, 105, 106, 107,
    136, 137, 167, 168, 169, 170, 171, 172, 173, 174, 175, 176, 177, 178, 179, 180,
    181, 182, 183, 184, 185, 186, 187, 188, 189, 190, 191, 192, 193, 194, 195, 196,
    197, 198, 223, 224, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234, 235, 244,
    245, 254, 255, 256, 257, 258, 259, 260, 261, 262, 263, 264, 266, 267, 268, 269,
    270, 271, 272, 273, 274, 275, 276, 277, 278, 279, 280, 281, 282, 283, 284, 285,
    286, 287, 288, 289, 290, 291, 292, 293, 294, 295, 296, 297, 298, 299, 300, 301,
    302, 303, 304, 305, 329, 330, 331, 337, 369, 370, 371, 372, 373, 374, 375, 376,
    377, 378, 379, 395, 396, 397, 398, 399, 400, 401, 402, 403, 404, 405, 406, 407,
    408, 409, 410, 411, 412, 413, 421, 422, 424, 425, 426, 431, 432, 433, 436, 437,
    452, 455, 459, 460, 461, 464, 465, 527, 538, 539, 557, 558, 559, 560, 561, 562,
    563, 564, 565, 566, 567, 568, 569, 570, 571, 572, 573, 574, 575, 576, 577, 578,
    579, 580, 582, 583, 584, 588, 589, 590, 591, 592, 593, 616, 617, 618, 661, 662,
    663, 664, 665, 666, 667, 668, 669, 670, 671, 672, 673, 674, 675, 676, 677, 678,
    679, 680, 681, 682, 683, 684, 685, 687, 701, 702, 703, 704, 705, 706, 707, 708,
    709, 710, 725, 727, 794, 795, 796, 797, 798, 799, 800, 801, 802, 803, 804, 805,
    806, 807, 808, 809, 810, 811, 812, 813, 814, 815, 816, 817, 818, 819, 820, 821,
    822, 823, 824, 825, 847, 858, 859, 860, 861, 862, 863, 864, 865, 866, 867, 868,
    869, 870, 871, 872, 873, 874, 875, 876, 877, 878, 879, 880, 881, 882, 883, 884,
    885, 886, 887, 888, 890, 897, 898, 899, 900, 901, 902, 903, 904, 905, 906, 907,
    908, 909, 910, 911, 912, 913, 914, 915, 916, 917, 918, 919, 920, 921, 922, 923,
    924, 925, 926, 927, 928, 929, 930, 931, 932, 933, 934, 935, 936, 937, 949, 950,
    951, 952, 953, 954, 955, 956, 957, 958, 959, 960, 985, 986, 989, 990, 991, 992,
    995, 996, 1001, 1002, 1003, 1004, 1025, 1026, 1027, 1032, 1033, 1034, 1036, 1037, 1040, 1044,
    1045, 1046, 1047, 1048, 1049, 1050, 1051, 1052, 1053, 1054, 1055, 1056, 1057, 1058, 1059, 1060,
    1079, 1081, 1082, 1083, 1084, 1086, 1087, 1088, 1090, 1091, 1092, 1095, 1096, 1097, 1101, 1102,
    1103, 1105, 1106, 1107, 1109, 1110, 1111, 1114, 1115, 1116, 1118, 1119, 1120, 1122, 1123, 1124,
    1128, 1129, 1130, 1132, 1133, 1134, 1136, 1137, 1138, 1141, 1142, 1144, 1146, 1174, 1175, 1176,
    1177, 1178, 1179, 1180, 1181, 1182, 1183, 1184, 1185, 1186, 1187, 1188, 1189, 1198, 1199, 1200,
    1201, 1202, 1203, 1204, 1205, 1206, 1207, 1208, 1209, 1210, 1211, 1212, 1213, 1222, 1223, 1224,
    1225, 1226, 1227, 1228, 1229, 1230, 1231, 1232, 1233, 1234, 1235, 1236, 1237, 1238, 1239, 1240,
    1241, 1242, 1243, 1244, 1245, 1247, 1248, 1249, 1260, 1261, 1262, 1263, 1268, 1269, 1270, 1272,
    1273, 1274, 1276, 1277, 1278, 1280, 1281, 1282, 1298, 1302,
];
pub const fn is_waterloggable(kind: BlockKind) -> bool { tag_contains(&TAG_WATERLOGGABLE, kind) }

/// Compile-time button check generated from `minecraft:tags/block/buttons.json`.
/// Expands to enum-variant patterns validated by the compiler (O(1), no table lookup).
#[macro_export]
macro_rules! is_button_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::BlockKind::StoneButton
            | $crate::BlockKind::OakButton
            | $crate::BlockKind::SpruceButton
            | $crate::BlockKind::BirchButton
            | $crate::BlockKind::JungleButton
            | $crate::BlockKind::AcaciaButton
            | $crate::BlockKind::CherryButton
            | $crate::BlockKind::DarkOakButton
            | $crate::BlockKind::PaleOakButton
            | $crate::BlockKind::MangroveButton
            | $crate::BlockKind::PoplarButton
            | $crate::BlockKind::BambooButton
            | $crate::BlockKind::CrimsonButton
            | $crate::BlockKind::WarpedButton
            | $crate::BlockKind::PolishedBlackstoneButton,
        )
    };
}

/// Compile-time `BlockState.isSignalSource()` check generated from 26.4.1 `*Block.class` overrides.
#[macro_export]
macro_rules! is_signal_source_kind {
    ($kind:expr) => {
        matches!($kind,
            $crate::BlockKind::AcaciaButton
            | $crate::BlockKind::AcaciaPressurePlate
            | $crate::BlockKind::BambooButton
            | $crate::BlockKind::BambooPressurePlate
            | $crate::BlockKind::BirchButton
            | $crate::BlockKind::BirchPressurePlate
            | $crate::BlockKind::CalibratedSculkSensor
            | $crate::BlockKind::CherryButton
            | $crate::BlockKind::CherryPressurePlate
            | $crate::BlockKind::Comparator
            | $crate::BlockKind::CrimsonButton
            | $crate::BlockKind::CrimsonPressurePlate
            | $crate::BlockKind::DarkOakButton
            | $crate::BlockKind::DarkOakPressurePlate
            | $crate::BlockKind::DaylightDetector
            | $crate::BlockKind::DetectorRail
            | $crate::BlockKind::HeavyWeightedPressurePlate
            | $crate::BlockKind::Jukebox
            | $crate::BlockKind::JungleButton
            | $crate::BlockKind::JunglePressurePlate
            | $crate::BlockKind::Lectern
            | $crate::BlockKind::Lever
            | $crate::BlockKind::LightWeightedPressurePlate
            | $crate::BlockKind::MangroveButton
            | $crate::BlockKind::MangrovePressurePlate
            | $crate::BlockKind::OakButton
            | $crate::BlockKind::OakPressurePlate
            | $crate::BlockKind::Observer
            | $crate::BlockKind::PaleOakButton
            | $crate::BlockKind::PaleOakPressurePlate
            | $crate::BlockKind::PolishedBlackstoneButton
            | $crate::BlockKind::PolishedBlackstonePressurePlate
            | $crate::BlockKind::PoplarButton
            | $crate::BlockKind::PoplarPressurePlate
            | $crate::BlockKind::RedstoneBlock
            | $crate::BlockKind::RedstoneTorch
            | $crate::BlockKind::RedstoneWallTorch
            | $crate::BlockKind::RedstoneWire
            | $crate::BlockKind::Repeater
            | $crate::BlockKind::SculkSensor
            | $crate::BlockKind::SpruceButton
            | $crate::BlockKind::SprucePressurePlate
            | $crate::BlockKind::StoneButton
            | $crate::BlockKind::StonePressurePlate
            | $crate::BlockKind::Target
            | $crate::BlockKind::TrappedChest
            | $crate::BlockKind::TripwireHook
            | $crate::BlockKind::WarpedButton
            | $crate::BlockKind::WarpedPressurePlate,
        )
    };
}
