//! Exhaustive 1311-kind family classification (generated from 26.4.1 jar + registry_779.gz).
//! Every `BlockKind` variant is listed explicitly; no wildcard arm exists.

use crate::generated::BlockKind;

/// Vanilla placement / support / update / orientation family.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[allow(non_camel_case_types)]
pub enum PlacementFamily {
    Anvil,
    AttachedStem,
    AxisPillar,
    BambooStalk,
    Banner,
    Barrel,
    Bed,
    Beehive,
    Bell,
    BigDripleaf,
    BigDripleafStem,
    BubbleColumn,
    CactusCane,
    Cake,
    CalibratedSculkSensor,
    Campfire,
    Candle,
    Carpet,
    CarvedPumpkin,
    CaveVines,
    CaveVinesPlant,
    Chain,
    Chest,
    ChiseledBookshelf,
    ChorusFlower,
    ChorusPlant,
    Cocoa,
    CommandBlock,
    Comparator,
    CopperBulb,
    CopperGolemStatue,
    CoralFan,
    CoralPlant,
    CoralWallFan,
    Crafter,
    CreakingHeart,
    Crop,
    CrystalCluster,
    DaylightDetector,
    DecoratedPot,
    Directional,
    Dispenser,
    Door,
    DriedGhast,
    EndPortalFrame,
    EndRod,
    EnderChest,
    Falling,
    Farmland,
    Fence,
    FenceGate,
    Fire,
    FlowerBed,
    FlowerPot,
    FluidCauldronComposter,
    Frogspawn,
    Furnace,
    Grindstone,
    GrowingPlant,
    HangingMoss,
    HangingRoots,
    HangingSign,
    Hopper,
    HugeMushroom,
    Icicle,
    Jigsaw,
    Jukebox,
    Ladder,
    Lantern,
    LeafLitter,
    Leaves,
    Lectern,
    LeverButton,
    Light,
    LightningRod,
    LilyPad,
    LitOnly,
    MangrovePropagule,
    MossyCarpet,
    MovingPiston,
    Multiface,
    NoteBlock,
    Observer,
    Pane,
    PistonBase,
    PistonHead,
    PitcherCrop,
    Plain,
    PlainPlant,
    PointedDripstone,
    PowderSnow,
    PoweredRail,
    PressurePlate,
    Rail,
    RedstoneTorch,
    RedstoneWallTorch,
    RedstoneWire,
    Repeater,
    RespawnAnchor,
    Sapling,
    Scaffolding,
    SculkCatalyst,
    SculkSensor,
    SculkShrieker,
    SeaPickle,
    Shelf,
    ShulkerBox,
    Skull,
    Slab,
    SmallDripleaf,
    SnifferEgg,
    SnowLayer,
    Snowy,
    Stairs,
    StandingSign,
    StructureBlock,
    TallPlant,
    Target,
    Torch,
    Trapdoor,
    TrialSpawner,
    Tripwire,
    TripwireHook,
    TurtleEgg,
    Vault,
    Vine,
    Wall,
    WallBanner,
    WallHangingSign,
    WallSign,
    WallSkull,
    WallTorch,
    WaterloggedPlain,
    WeightedPressurePlate,
}

/// Compile-time exhaustive map over all 1311 `BlockKind` variants.
pub const fn family(kind: BlockKind) -> PlacementFamily {
    match kind {
        BlockKind::Anvil | BlockKind::ChippedAnvil | BlockKind::DamagedAnvil => PlacementFamily::Anvil,
        BlockKind::AttachedPumpkinStem | BlockKind::AttachedMelonStem => PlacementFamily::AttachedStem,
        BlockKind::PaleOakWood | BlockKind::OakLog | BlockKind::SpruceLog | BlockKind::BirchLog | BlockKind::JungleLog
            | BlockKind::AcaciaLog | BlockKind::CherryLog | BlockKind::DarkOakLog | BlockKind::PaleOakLog | BlockKind::MangroveLog
            | BlockKind::PoplarLog | BlockKind::MuddyMangroveRoots | BlockKind::BambooBlock | BlockKind::StrippedSpruceLog | BlockKind::StrippedBirchLog
            | BlockKind::StrippedJungleLog | BlockKind::StrippedAcaciaLog | BlockKind::StrippedCherryLog | BlockKind::StrippedDarkOakLog | BlockKind::StrippedPaleOakLog
            | BlockKind::StrippedOakLog | BlockKind::StrippedMangroveLog | BlockKind::StrippedPoplarLog | BlockKind::StrippedBambooBlock | BlockKind::OakWood
            | BlockKind::SpruceWood | BlockKind::BirchWood | BlockKind::JungleWood | BlockKind::AcaciaWood | BlockKind::CherryWood
            | BlockKind::DarkOakWood | BlockKind::MangroveWood | BlockKind::PoplarWood | BlockKind::StrippedOakWood | BlockKind::StrippedSpruceWood
            | BlockKind::StrippedBirchWood | BlockKind::StrippedJungleWood | BlockKind::StrippedAcaciaWood | BlockKind::StrippedCherryWood | BlockKind::StrippedDarkOakWood
            | BlockKind::StrippedPaleOakWood | BlockKind::StrippedMangroveWood | BlockKind::StrippedPoplarWood | BlockKind::Basalt | BlockKind::PolishedBasalt
            | BlockKind::NetherPortal | BlockKind::QuartzPillar | BlockKind::HayBlock | BlockKind::PurpurPillar | BlockKind::BoneBlock
            | BlockKind::WarpedStem | BlockKind::StrippedWarpedStem | BlockKind::WarpedHyphae | BlockKind::StrippedWarpedHyphae | BlockKind::CrimsonStem
            | BlockKind::StrippedCrimsonStem | BlockKind::CrimsonHyphae | BlockKind::StrippedCrimsonHyphae | BlockKind::CalcitePillar | BlockKind::Deepslate
            | BlockKind::InfestedDeepslate | BlockKind::OchreFroglight | BlockKind::VerdantFroglight | BlockKind::PearlescentFroglight => PlacementFamily::AxisPillar,
        BlockKind::Bamboo => PlacementFamily::BambooStalk,
        BlockKind::WhiteBanner | BlockKind::OrangeBanner | BlockKind::MagentaBanner | BlockKind::LightBlueBanner | BlockKind::YellowBanner
            | BlockKind::LimeBanner | BlockKind::PinkBanner | BlockKind::GrayBanner | BlockKind::LightGrayBanner | BlockKind::CyanBanner
            | BlockKind::PurpleBanner | BlockKind::BlueBanner | BlockKind::BrownBanner | BlockKind::GreenBanner | BlockKind::RedBanner
            | BlockKind::BlackBanner => PlacementFamily::Banner,
        BlockKind::Barrel => PlacementFamily::Barrel,
        BlockKind::WhiteBed | BlockKind::OrangeBed | BlockKind::MagentaBed | BlockKind::LightBlueBed | BlockKind::YellowBed
            | BlockKind::LimeBed | BlockKind::PinkBed | BlockKind::GrayBed | BlockKind::LightGrayBed | BlockKind::CyanBed
            | BlockKind::PurpleBed | BlockKind::BlueBed | BlockKind::BrownBed | BlockKind::GreenBed | BlockKind::RedBed
            | BlockKind::BlackBed | BlockKind::StrawBed => PlacementFamily::Bed,
        BlockKind::BeeNest | BlockKind::Beehive => PlacementFamily::Beehive,
        BlockKind::Bell => PlacementFamily::Bell,
        BlockKind::BigDripleaf => PlacementFamily::BigDripleaf,
        BlockKind::BigDripleafStem => PlacementFamily::BigDripleafStem,
        BlockKind::BubbleColumn => PlacementFamily::BubbleColumn,
        BlockKind::Cactus | BlockKind::SugarCane => PlacementFamily::CactusCane,
        BlockKind::Cake => PlacementFamily::Cake,
        BlockKind::CalibratedSculkSensor => PlacementFamily::CalibratedSculkSensor,
        BlockKind::Campfire | BlockKind::SoulCampfire => PlacementFamily::Campfire,
        BlockKind::Candle | BlockKind::WhiteCandle | BlockKind::OrangeCandle | BlockKind::MagentaCandle | BlockKind::LightBlueCandle
            | BlockKind::YellowCandle | BlockKind::LimeCandle | BlockKind::PinkCandle | BlockKind::GrayCandle | BlockKind::LightGrayCandle
            | BlockKind::CyanCandle | BlockKind::PurpleCandle | BlockKind::BlueCandle | BlockKind::BrownCandle | BlockKind::GreenCandle
            | BlockKind::RedCandle | BlockKind::BlackCandle => PlacementFamily::Candle,
        BlockKind::WhiteCarpet | BlockKind::OrangeCarpet | BlockKind::MagentaCarpet | BlockKind::LightBlueCarpet | BlockKind::YellowCarpet
            | BlockKind::LimeCarpet | BlockKind::PinkCarpet | BlockKind::GrayCarpet | BlockKind::LightGrayCarpet | BlockKind::CyanCarpet
            | BlockKind::PurpleCarpet | BlockKind::BlueCarpet | BlockKind::BrownCarpet | BlockKind::GreenCarpet | BlockKind::RedCarpet
            | BlockKind::BlackCarpet | BlockKind::MossCarpet => PlacementFamily::Carpet,
        BlockKind::CarvedPumpkin | BlockKind::JackOLantern => PlacementFamily::CarvedPumpkin,
        BlockKind::CaveVines => PlacementFamily::CaveVines,
        BlockKind::CaveVinesPlant => PlacementFamily::CaveVinesPlant,
        BlockKind::IronChain | BlockKind::CopperChain | BlockKind::ExposedCopperChain | BlockKind::WeatheredCopperChain | BlockKind::OxidizedCopperChain
            | BlockKind::WaxedCopperChain | BlockKind::WaxedExposedCopperChain | BlockKind::WaxedWeatheredCopperChain | BlockKind::WaxedOxidizedCopperChain => PlacementFamily::Chain,
        BlockKind::Chest | BlockKind::TrappedChest | BlockKind::CopperChest | BlockKind::ExposedCopperChest | BlockKind::WeatheredCopperChest
            | BlockKind::OxidizedCopperChest | BlockKind::WaxedCopperChest | BlockKind::WaxedExposedCopperChest | BlockKind::WaxedWeatheredCopperChest | BlockKind::WaxedOxidizedCopperChest => PlacementFamily::Chest,
        BlockKind::ChiseledBookshelf => PlacementFamily::ChiseledBookshelf,
        BlockKind::ChorusFlower => PlacementFamily::ChorusFlower,
        BlockKind::ChorusPlant => PlacementFamily::ChorusPlant,
        BlockKind::Cocoa | BlockKind::ShelfMushroom => PlacementFamily::Cocoa,
        BlockKind::CommandBlock | BlockKind::RepeatingCommandBlock | BlockKind::ChainCommandBlock => PlacementFamily::CommandBlock,
        BlockKind::Comparator => PlacementFamily::Comparator,
        BlockKind::CopperBulb | BlockKind::ExposedCopperBulb | BlockKind::WeatheredCopperBulb | BlockKind::OxidizedCopperBulb | BlockKind::WaxedCopperBulb
            | BlockKind::WaxedExposedCopperBulb | BlockKind::WaxedWeatheredCopperBulb | BlockKind::WaxedOxidizedCopperBulb => PlacementFamily::CopperBulb,
        BlockKind::CopperGolemStatue | BlockKind::ExposedCopperGolemStatue | BlockKind::WeatheredCopperGolemStatue | BlockKind::OxidizedCopperGolemStatue | BlockKind::WaxedCopperGolemStatue
            | BlockKind::WaxedExposedCopperGolemStatue | BlockKind::WaxedWeatheredCopperGolemStatue | BlockKind::WaxedOxidizedCopperGolemStatue => PlacementFamily::CopperGolemStatue,
        BlockKind::DeadTubeCoralFan | BlockKind::DeadBrainCoralFan | BlockKind::DeadBubbleCoralFan | BlockKind::DeadFireCoralFan | BlockKind::DeadHornCoralFan
            | BlockKind::TubeCoralFan | BlockKind::BrainCoralFan | BlockKind::BubbleCoralFan | BlockKind::FireCoralFan | BlockKind::HornCoralFan => PlacementFamily::CoralFan,
        BlockKind::DeadTubeCoral | BlockKind::DeadBrainCoral | BlockKind::DeadBubbleCoral | BlockKind::DeadFireCoral | BlockKind::DeadHornCoral
            | BlockKind::TubeCoral | BlockKind::BrainCoral | BlockKind::BubbleCoral | BlockKind::FireCoral | BlockKind::HornCoral => PlacementFamily::CoralPlant,
        BlockKind::DeadTubeCoralWallFan | BlockKind::DeadBrainCoralWallFan | BlockKind::DeadBubbleCoralWallFan | BlockKind::DeadFireCoralWallFan | BlockKind::DeadHornCoralWallFan
            | BlockKind::TubeCoralWallFan | BlockKind::BrainCoralWallFan | BlockKind::BubbleCoralWallFan | BlockKind::FireCoralWallFan | BlockKind::HornCoralWallFan => PlacementFamily::CoralWallFan,
        BlockKind::Crafter => PlacementFamily::Crafter,
        BlockKind::CreakingHeart => PlacementFamily::CreakingHeart,
        BlockKind::Wheat | BlockKind::PumpkinStem | BlockKind::MelonStem | BlockKind::NetherWart | BlockKind::Carrots
            | BlockKind::Potatoes | BlockKind::TorchflowerCrop | BlockKind::Beetroots | BlockKind::SweetBerryBush => PlacementFamily::Crop,
        BlockKind::IceCrystal | BlockKind::AmethystCluster | BlockKind::LargeAmethystBud | BlockKind::MediumAmethystBud | BlockKind::SmallAmethystBud => PlacementFamily::CrystalCluster,
        BlockKind::DaylightDetector => PlacementFamily::DaylightDetector,
        BlockKind::DecoratedPot => PlacementFamily::DecoratedPot,
        BlockKind::WhiteGlazedTerracotta | BlockKind::OrangeGlazedTerracotta | BlockKind::MagentaGlazedTerracotta | BlockKind::LightBlueGlazedTerracotta | BlockKind::YellowGlazedTerracotta
            | BlockKind::LimeGlazedTerracotta | BlockKind::PinkGlazedTerracotta | BlockKind::GrayGlazedTerracotta | BlockKind::LightGrayGlazedTerracotta | BlockKind::CyanGlazedTerracotta
            | BlockKind::PurpleGlazedTerracotta | BlockKind::BlueGlazedTerracotta | BlockKind::BrownGlazedTerracotta | BlockKind::GreenGlazedTerracotta | BlockKind::RedGlazedTerracotta
            | BlockKind::BlackGlazedTerracotta | BlockKind::Loom | BlockKind::Stonecutter => PlacementFamily::Directional,
        BlockKind::Dispenser | BlockKind::Dropper => PlacementFamily::Dispenser,
        BlockKind::OakDoor | BlockKind::IronDoor | BlockKind::SpruceDoor | BlockKind::BirchDoor | BlockKind::JungleDoor
            | BlockKind::AcaciaDoor | BlockKind::CherryDoor | BlockKind::DarkOakDoor | BlockKind::PaleOakDoor | BlockKind::MangroveDoor
            | BlockKind::PoplarDoor | BlockKind::BambooDoor | BlockKind::CrimsonDoor | BlockKind::WarpedDoor | BlockKind::CopperDoor
            | BlockKind::ExposedCopperDoor | BlockKind::WeatheredCopperDoor | BlockKind::OxidizedCopperDoor | BlockKind::WaxedCopperDoor | BlockKind::WaxedExposedCopperDoor
            | BlockKind::WaxedWeatheredCopperDoor | BlockKind::WaxedOxidizedCopperDoor => PlacementFamily::Door,
        BlockKind::DriedGhast => PlacementFamily::DriedGhast,
        BlockKind::EndPortalFrame => PlacementFamily::EndPortalFrame,
        BlockKind::EndRod => PlacementFamily::EndRod,
        BlockKind::EnderChest => PlacementFamily::EnderChest,
        BlockKind::Sand | BlockKind::RedSand | BlockKind::Gravel | BlockKind::SnowBlock | BlockKind::DragonEgg => PlacementFamily::Falling,
        BlockKind::Farmland => PlacementFamily::Farmland,
        BlockKind::OakFence | BlockKind::NetherBrickFence | BlockKind::SpruceFence | BlockKind::BirchFence | BlockKind::JungleFence
            | BlockKind::AcaciaFence | BlockKind::CherryFence | BlockKind::DarkOakFence | BlockKind::PaleOakFence | BlockKind::MangroveFence
            | BlockKind::PoplarFence | BlockKind::BambooFence | BlockKind::CrimsonFence | BlockKind::WarpedFence => PlacementFamily::Fence,
        BlockKind::OakFenceGate | BlockKind::SpruceFenceGate | BlockKind::BirchFenceGate | BlockKind::JungleFenceGate | BlockKind::AcaciaFenceGate
            | BlockKind::CherryFenceGate | BlockKind::DarkOakFenceGate | BlockKind::PaleOakFenceGate | BlockKind::MangroveFenceGate | BlockKind::PoplarFenceGate
            | BlockKind::BambooFenceGate | BlockKind::CrimsonFenceGate | BlockKind::WarpedFenceGate => PlacementFamily::FenceGate,
        BlockKind::Fire => PlacementFamily::Fire,
        BlockKind::PinkPetals | BlockKind::Wildflowers => PlacementFamily::FlowerBed,
        BlockKind::FlowerPot | BlockKind::PottedTorchflower | BlockKind::PottedOakSapling | BlockKind::PottedSpruceSapling | BlockKind::PottedBirchSapling
            | BlockKind::PottedJungleSapling | BlockKind::PottedAcaciaSapling | BlockKind::PottedCherrySapling | BlockKind::PottedDarkOakSapling | BlockKind::PottedPaleOakSapling
            | BlockKind::PottedPoplarSapling | BlockKind::PottedMangrovePropagule | BlockKind::PottedFern | BlockKind::PottedDandelion | BlockKind::PottedGoldenDandelion
            | BlockKind::PottedPoppy | BlockKind::PottedBlueOrchid | BlockKind::PottedAllium | BlockKind::PottedAzureBluet | BlockKind::PottedRedTulip
            | BlockKind::PottedOrangeTulip | BlockKind::PottedWhiteTulip | BlockKind::PottedPinkTulip | BlockKind::PottedOxeyeDaisy | BlockKind::PottedCornflower
            | BlockKind::PottedLilyOfTheValley | BlockKind::PottedWitherRose | BlockKind::PottedRedMushroom | BlockKind::PottedBrownMushroom | BlockKind::PottedDeadBush
            | BlockKind::PottedCactus | BlockKind::PottedBamboo | BlockKind::PottedCrimsonFungus | BlockKind::PottedWarpedFungus | BlockKind::PottedCrimsonRoots
            | BlockKind::PottedWarpedRoots | BlockKind::PottedAzaleaBush | BlockKind::PottedFloweringAzaleaBush | BlockKind::PottedOpenEyeblossom | BlockKind::PottedClosedEyeblossom => PlacementFamily::FlowerPot,
        BlockKind::Water | BlockKind::Lava | BlockKind::WaterCauldron | BlockKind::PowderSnowCauldron | BlockKind::Composter => PlacementFamily::FluidCauldronComposter,
        BlockKind::Frogspawn => PlacementFamily::Frogspawn,
        BlockKind::Furnace | BlockKind::Smoker | BlockKind::BlastFurnace => PlacementFamily::Furnace,
        BlockKind::Grindstone => PlacementFamily::Grindstone,
        BlockKind::Kelp | BlockKind::WeepingVines | BlockKind::TwistingVines => PlacementFamily::GrowingPlant,
        BlockKind::PaleHangingMoss => PlacementFamily::HangingMoss,
        BlockKind::HangingRoots => PlacementFamily::HangingRoots,
        BlockKind::OakHangingSign | BlockKind::SpruceHangingSign | BlockKind::BirchHangingSign | BlockKind::AcaciaHangingSign | BlockKind::CherryHangingSign
            | BlockKind::JungleHangingSign | BlockKind::DarkOakHangingSign | BlockKind::PaleOakHangingSign | BlockKind::CrimsonHangingSign | BlockKind::WarpedHangingSign
            | BlockKind::MangroveHangingSign | BlockKind::PoplarHangingSign | BlockKind::BambooHangingSign => PlacementFamily::HangingSign,
        BlockKind::Hopper => PlacementFamily::Hopper,
        BlockKind::BrownMushroomBlock | BlockKind::RedMushroomBlock | BlockKind::MushroomStem => PlacementFamily::HugeMushroom,
        BlockKind::Icicle => PlacementFamily::Icicle,
        BlockKind::Jigsaw => PlacementFamily::Jigsaw,
        BlockKind::Jukebox => PlacementFamily::Jukebox,
        BlockKind::Ladder => PlacementFamily::Ladder,
        BlockKind::Lantern | BlockKind::SoulLantern | BlockKind::CopperLantern | BlockKind::ExposedCopperLantern | BlockKind::WeatheredCopperLantern
            | BlockKind::OxidizedCopperLantern | BlockKind::WaxedCopperLantern | BlockKind::WaxedExposedCopperLantern | BlockKind::WaxedWeatheredCopperLantern | BlockKind::WaxedOxidizedCopperLantern => PlacementFamily::Lantern,
        BlockKind::LeafLitter => PlacementFamily::LeafLitter,
        BlockKind::OakLeaves | BlockKind::SpruceLeaves | BlockKind::BirchLeaves | BlockKind::JungleLeaves | BlockKind::AcaciaLeaves
            | BlockKind::CherryLeaves | BlockKind::DarkOakLeaves | BlockKind::PaleOakLeaves | BlockKind::MangroveLeaves | BlockKind::RedPoplarLeaves
            | BlockKind::OrangePoplarLeaves | BlockKind::YellowPoplarLeaves | BlockKind::AzaleaLeaves | BlockKind::FloweringAzaleaLeaves => PlacementFamily::Leaves,
        BlockKind::Lectern => PlacementFamily::Lectern,
        BlockKind::Lever | BlockKind::StoneButton | BlockKind::OakButton | BlockKind::SpruceButton | BlockKind::BirchButton
            | BlockKind::JungleButton | BlockKind::AcaciaButton | BlockKind::CherryButton | BlockKind::DarkOakButton | BlockKind::PaleOakButton
            | BlockKind::MangroveButton | BlockKind::PoplarButton | BlockKind::BambooButton | BlockKind::CrimsonButton | BlockKind::WarpedButton
            | BlockKind::PolishedBlackstoneButton => PlacementFamily::LeverButton,
        BlockKind::Light => PlacementFamily::Light,
        BlockKind::LightningRod | BlockKind::ExposedLightningRod | BlockKind::WeatheredLightningRod | BlockKind::OxidizedLightningRod | BlockKind::WaxedLightningRod
            | BlockKind::WaxedExposedLightningRod | BlockKind::WaxedWeatheredLightningRod | BlockKind::WaxedOxidizedLightningRod => PlacementFamily::LightningRod,
        BlockKind::LilyPad => PlacementFamily::LilyPad,
        BlockKind::RedstoneLamp | BlockKind::CandleCake | BlockKind::WhiteCandleCake | BlockKind::OrangeCandleCake | BlockKind::MagentaCandleCake
            | BlockKind::LightBlueCandleCake | BlockKind::YellowCandleCake | BlockKind::LimeCandleCake | BlockKind::PinkCandleCake | BlockKind::GrayCandleCake
            | BlockKind::LightGrayCandleCake | BlockKind::CyanCandleCake | BlockKind::PurpleCandleCake | BlockKind::BlueCandleCake | BlockKind::BrownCandleCake
            | BlockKind::GreenCandleCake | BlockKind::RedCandleCake | BlockKind::BlackCandleCake => PlacementFamily::LitOnly,
        BlockKind::MangrovePropagule => PlacementFamily::MangrovePropagule,
        BlockKind::PaleMossCarpet => PlacementFamily::MossyCarpet,
        BlockKind::MovingPiston => PlacementFamily::MovingPiston,
        BlockKind::GlowLichen | BlockKind::ResinClump | BlockKind::SculkVein => PlacementFamily::Multiface,
        BlockKind::NoteBlock => PlacementFamily::NoteBlock,
        BlockKind::Observer => PlacementFamily::Observer,
        BlockKind::IronBars | BlockKind::CopperBars | BlockKind::ExposedCopperBars | BlockKind::WeatheredCopperBars | BlockKind::OxidizedCopperBars
            | BlockKind::WaxedCopperBars | BlockKind::WaxedExposedCopperBars | BlockKind::WaxedWeatheredCopperBars | BlockKind::WaxedOxidizedCopperBars | BlockKind::GlassPane
            | BlockKind::WhiteStainedGlassPane | BlockKind::OrangeStainedGlassPane | BlockKind::MagentaStainedGlassPane | BlockKind::LightBlueStainedGlassPane | BlockKind::YellowStainedGlassPane
            | BlockKind::LimeStainedGlassPane | BlockKind::PinkStainedGlassPane | BlockKind::GrayStainedGlassPane | BlockKind::LightGrayStainedGlassPane | BlockKind::CyanStainedGlassPane
            | BlockKind::PurpleStainedGlassPane | BlockKind::BlueStainedGlassPane | BlockKind::BrownStainedGlassPane | BlockKind::GreenStainedGlassPane | BlockKind::RedStainedGlassPane
            | BlockKind::BlackStainedGlassPane => PlacementFamily::Pane,
        BlockKind::StickyPiston | BlockKind::Piston => PlacementFamily::PistonBase,
        BlockKind::PistonHead => PlacementFamily::PistonHead,
        BlockKind::PitcherCrop => PlacementFamily::PitcherCrop,
        BlockKind::Air | BlockKind::Stone | BlockKind::Granite | BlockKind::PolishedGranite | BlockKind::Diorite
            | BlockKind::PolishedDiorite | BlockKind::Andesite | BlockKind::PolishedAndesite | BlockKind::Dirt | BlockKind::CoarseDirt
            | BlockKind::Cobblestone | BlockKind::OakPlanks | BlockKind::SprucePlanks | BlockKind::BirchPlanks | BlockKind::JunglePlanks
            | BlockKind::AcaciaPlanks | BlockKind::CherryPlanks | BlockKind::DarkOakPlanks | BlockKind::PaleOakPlanks | BlockKind::MangrovePlanks
            | BlockKind::PoplarPlanks | BlockKind::BambooPlanks | BlockKind::BambooMosaic | BlockKind::Bedrock | BlockKind::SuspiciousSand
            | BlockKind::SuspiciousGravel | BlockKind::GoldOre | BlockKind::DeepslateGoldOre | BlockKind::IronOre | BlockKind::DeepslateIronOre
            | BlockKind::CoalOre | BlockKind::DeepslateCoalOre | BlockKind::NetherGoldOre | BlockKind::Sponge | BlockKind::WetSponge
            | BlockKind::Glass | BlockKind::LapisOre | BlockKind::DeepslateLapisOre | BlockKind::LapisBlock | BlockKind::Sandstone
            | BlockKind::ChiseledSandstone | BlockKind::CutSandstone | BlockKind::WhiteWool | BlockKind::OrangeWool | BlockKind::MagentaWool
            | BlockKind::LightBlueWool | BlockKind::YellowWool | BlockKind::LimeWool | BlockKind::PinkWool | BlockKind::GrayWool
            | BlockKind::LightGrayWool | BlockKind::CyanWool | BlockKind::PurpleWool | BlockKind::BlueWool | BlockKind::BrownWool
            | BlockKind::GreenWool | BlockKind::RedWool | BlockKind::BlackWool | BlockKind::GoldBlock | BlockKind::IronBlock
            | BlockKind::Bricks | BlockKind::Tnt | BlockKind::Bookshelf | BlockKind::MossyCobblestone | BlockKind::Obsidian
            | BlockKind::Spawner | BlockKind::DiamondOre | BlockKind::DeepslateDiamondOre | BlockKind::DiamondBlock | BlockKind::CraftingTable
            | BlockKind::RedstoneOre | BlockKind::DeepslateRedstoneOre | BlockKind::Ice | BlockKind::SnowBricks | BlockKind::Clay
            | BlockKind::Netherrack | BlockKind::SoulSand | BlockKind::SoulSoil | BlockKind::Glowstone | BlockKind::WhiteStainedGlass
            | BlockKind::OrangeStainedGlass | BlockKind::MagentaStainedGlass | BlockKind::LightBlueStainedGlass | BlockKind::YellowStainedGlass | BlockKind::LimeStainedGlass
            | BlockKind::PinkStainedGlass | BlockKind::GrayStainedGlass | BlockKind::LightGrayStainedGlass | BlockKind::CyanStainedGlass | BlockKind::PurpleStainedGlass
            | BlockKind::BlueStainedGlass | BlockKind::BrownStainedGlass | BlockKind::GreenStainedGlass | BlockKind::RedStainedGlass | BlockKind::BlackStainedGlass
            | BlockKind::StoneBricks | BlockKind::MossyStoneBricks | BlockKind::CrackedStoneBricks | BlockKind::ChiseledStoneBricks | BlockKind::PackedMud
            | BlockKind::MudBricks | BlockKind::InfestedStone | BlockKind::InfestedCobblestone | BlockKind::InfestedStoneBricks | BlockKind::InfestedMossyStoneBricks
            | BlockKind::InfestedCrackedStoneBricks | BlockKind::InfestedChiseledStoneBricks | BlockKind::Pumpkin | BlockKind::Melon | BlockKind::ResinBlock
            | BlockKind::ResinBricks | BlockKind::ChiseledResinBricks | BlockKind::NetherBricks | BlockKind::EnchantingTable | BlockKind::BrewingStand
            | BlockKind::Cauldron | BlockKind::LavaCauldron | BlockKind::EndPortal | BlockKind::EndStone | BlockKind::EmeraldOre
            | BlockKind::DeepslateEmeraldOre | BlockKind::EmeraldBlock | BlockKind::Beacon | BlockKind::RedstoneBlock | BlockKind::NetherQuartzOre
            | BlockKind::QuartzBlock | BlockKind::ChiseledQuartzBlock | BlockKind::WhiteTerracotta | BlockKind::OrangeTerracotta | BlockKind::MagentaTerracotta
            | BlockKind::LightBlueTerracotta | BlockKind::YellowTerracotta | BlockKind::LimeTerracotta | BlockKind::PinkTerracotta | BlockKind::GrayTerracotta
            | BlockKind::LightGrayTerracotta | BlockKind::CyanTerracotta | BlockKind::PurpleTerracotta | BlockKind::BlueTerracotta | BlockKind::BrownTerracotta
            | BlockKind::GreenTerracotta | BlockKind::RedTerracotta | BlockKind::BlackTerracotta | BlockKind::SlimeBlock | BlockKind::Prismarine
            | BlockKind::PrismarineBricks | BlockKind::DarkPrismarine | BlockKind::SeaLantern | BlockKind::Terracotta | BlockKind::CoalBlock
            | BlockKind::PackedIce | BlockKind::PackedIceBricks | BlockKind::ChiseledPackedIce | BlockKind::RedSandstone | BlockKind::ChiseledRedSandstone
            | BlockKind::CutRedSandstone | BlockKind::SmoothStone | BlockKind::SmoothSandstone | BlockKind::SmoothQuartz | BlockKind::SmoothRedSandstone
            | BlockKind::PurpurBlock | BlockKind::EndStoneBricks | BlockKind::DirtPath | BlockKind::EndGateway | BlockKind::FrostedIce
            | BlockKind::BrittleIce | BlockKind::MagmaBlock | BlockKind::NetherWartBlock | BlockKind::RedNetherBricks | BlockKind::StructureVoid
            | BlockKind::WhiteConcrete | BlockKind::OrangeConcrete | BlockKind::MagentaConcrete | BlockKind::LightBlueConcrete | BlockKind::YellowConcrete
            | BlockKind::LimeConcrete | BlockKind::PinkConcrete | BlockKind::GrayConcrete | BlockKind::LightGrayConcrete | BlockKind::CyanConcrete
            | BlockKind::PurpleConcrete | BlockKind::BlueConcrete | BlockKind::BrownConcrete | BlockKind::GreenConcrete | BlockKind::RedConcrete
            | BlockKind::BlackConcrete | BlockKind::WhiteConcretePowder | BlockKind::OrangeConcretePowder | BlockKind::MagentaConcretePowder | BlockKind::LightBlueConcretePowder
            | BlockKind::YellowConcretePowder | BlockKind::LimeConcretePowder | BlockKind::PinkConcretePowder | BlockKind::GrayConcretePowder | BlockKind::LightGrayConcretePowder
            | BlockKind::CyanConcretePowder | BlockKind::PurpleConcretePowder | BlockKind::BlueConcretePowder | BlockKind::BrownConcretePowder | BlockKind::GreenConcretePowder
            | BlockKind::RedConcretePowder | BlockKind::BlackConcretePowder | BlockKind::DriedKelpBlock | BlockKind::DeadTubeCoralBlock | BlockKind::DeadBrainCoralBlock
            | BlockKind::DeadBubbleCoralBlock | BlockKind::DeadFireCoralBlock | BlockKind::DeadHornCoralBlock | BlockKind::TubeCoralBlock | BlockKind::BrainCoralBlock
            | BlockKind::BubbleCoralBlock | BlockKind::FireCoralBlock | BlockKind::HornCoralBlock | BlockKind::BlueIce | BlockKind::BambooSapling
            | BlockKind::VoidAir | BlockKind::CaveAir | BlockKind::CartographyTable | BlockKind::FletchingTable | BlockKind::SmithingTable
            | BlockKind::WarpedNylium | BlockKind::WarpedWartBlock | BlockKind::CrimsonNylium | BlockKind::Shroomlight | BlockKind::CrimsonPlanks
            | BlockKind::WarpedPlanks | BlockKind::TestInstanceBlock | BlockKind::HoneyBlock | BlockKind::HoneycombBlock | BlockKind::NetheriteBlock
            | BlockKind::AncientDebris | BlockKind::CryingObsidian | BlockKind::Lodestone | BlockKind::Blackstone | BlockKind::PolishedBlackstone
            | BlockKind::PolishedBlackstoneBricks | BlockKind::CrackedPolishedBlackstoneBricks | BlockKind::ChiseledPolishedBlackstone | BlockKind::GildedBlackstone | BlockKind::ChiseledNetherBricks
            | BlockKind::CrackedNetherBricks | BlockKind::QuartzBricks | BlockKind::AmethystBlock | BlockKind::BuddingAmethyst | BlockKind::Tuff
            | BlockKind::PolishedTuff | BlockKind::ChiseledTuff | BlockKind::TuffBricks | BlockKind::ChiseledTuffBricks | BlockKind::Sulfur
            | BlockKind::PotentSulfur | BlockKind::PolishedSulfur | BlockKind::SulfurBricks | BlockKind::ChiseledSulfur | BlockKind::Cinnabar
            | BlockKind::PolishedCinnabar | BlockKind::CinnabarBricks | BlockKind::ChiseledCinnabar | BlockKind::Calcite | BlockKind::PolishedCalcite
            | BlockKind::PolishedCalciteBricks | BlockKind::TintedGlass | BlockKind::Sculk | BlockKind::ChiseledSoulshale | BlockKind::CopperBlock
            | BlockKind::ExposedCopper | BlockKind::WeatheredCopper | BlockKind::OxidizedCopper | BlockKind::WaxedCopperBlock | BlockKind::WaxedExposedCopper
            | BlockKind::WaxedWeatheredCopper | BlockKind::WaxedOxidizedCopper | BlockKind::CopperOre | BlockKind::DeepslateCopperOre | BlockKind::CutCopper
            | BlockKind::ExposedCutCopper | BlockKind::WeatheredCutCopper | BlockKind::OxidizedCutCopper | BlockKind::WaxedCutCopper | BlockKind::WaxedExposedCutCopper
            | BlockKind::WaxedWeatheredCutCopper | BlockKind::WaxedOxidizedCutCopper | BlockKind::ChiseledCopper | BlockKind::ExposedChiseledCopper | BlockKind::WeatheredChiseledCopper
            | BlockKind::OxidizedChiseledCopper | BlockKind::WaxedChiseledCopper | BlockKind::WaxedExposedChiseledCopper | BlockKind::WaxedWeatheredChiseledCopper | BlockKind::WaxedOxidizedChiseledCopper
            | BlockKind::DripstoneBlock | BlockKind::MossBlock | BlockKind::RootedDirt | BlockKind::Mud | BlockKind::CobbledDeepslate
            | BlockKind::PolishedDeepslate | BlockKind::DeepslateTiles | BlockKind::DeepslateBricks | BlockKind::ChiseledDeepslate | BlockKind::CrackedDeepslateBricks
            | BlockKind::CrackedDeepslateTiles | BlockKind::SmoothBasalt | BlockKind::RawIronBlock | BlockKind::RawCopperBlock | BlockKind::RawGoldBlock
            | BlockKind::ReinforcedDeepslate | BlockKind::PaleMossBlock => PlacementFamily::Plain,
        BlockKind::Cobweb | BlockKind::ShortGrass | BlockKind::Fern | BlockKind::DeadBush | BlockKind::Bush
            | BlockKind::RedShrub | BlockKind::ShortDryGrass | BlockKind::TallDryGrass | BlockKind::Seagrass | BlockKind::Dandelion
            | BlockKind::GoldenDandelion | BlockKind::Torchflower | BlockKind::Poppy | BlockKind::BlueOrchid | BlockKind::Allium
            | BlockKind::AzureBluet | BlockKind::RedTulip | BlockKind::OrangeTulip | BlockKind::WhiteTulip | BlockKind::PinkTulip
            | BlockKind::OxeyeDaisy | BlockKind::Cornflower | BlockKind::WitherRose | BlockKind::LilyOfTheValley | BlockKind::BrownMushroom
            | BlockKind::RedMushroom | BlockKind::SoulFire | BlockKind::CactusFlower | BlockKind::KelpPlant | BlockKind::WarpedFungus
            | BlockKind::WarpedRoots | BlockKind::NetherSprouts | BlockKind::CrimsonFungus | BlockKind::WeepingVinesPlant | BlockKind::TwistingVinesPlant
            | BlockKind::CrimsonRoots | BlockKind::SporeBlossom | BlockKind::Azalea | BlockKind::FloweringAzalea | BlockKind::OpenEyeblossom
            | BlockKind::ClosedEyeblossom | BlockKind::FireflyBush => PlacementFamily::PlainPlant,
        BlockKind::PointedDripstone | BlockKind::SulfurSpike => PlacementFamily::PointedDripstone,
        BlockKind::PowderSnow => PlacementFamily::PowderSnow,
        BlockKind::PoweredRail | BlockKind::DetectorRail | BlockKind::ActivatorRail => PlacementFamily::PoweredRail,
        BlockKind::StonePressurePlate | BlockKind::OakPressurePlate | BlockKind::SprucePressurePlate | BlockKind::BirchPressurePlate | BlockKind::JunglePressurePlate
            | BlockKind::AcaciaPressurePlate | BlockKind::CherryPressurePlate | BlockKind::DarkOakPressurePlate | BlockKind::PaleOakPressurePlate | BlockKind::MangrovePressurePlate
            | BlockKind::PoplarPressurePlate | BlockKind::BambooPressurePlate | BlockKind::CrimsonPressurePlate | BlockKind::WarpedPressurePlate | BlockKind::PolishedBlackstonePressurePlate => PlacementFamily::PressurePlate,
        BlockKind::Rail => PlacementFamily::Rail,
        BlockKind::RedstoneTorch => PlacementFamily::RedstoneTorch,
        BlockKind::RedstoneWallTorch => PlacementFamily::RedstoneWallTorch,
        BlockKind::RedstoneWire => PlacementFamily::RedstoneWire,
        BlockKind::Repeater => PlacementFamily::Repeater,
        BlockKind::RespawnAnchor => PlacementFamily::RespawnAnchor,
        BlockKind::OakSapling | BlockKind::SpruceSapling | BlockKind::BirchSapling | BlockKind::JungleSapling | BlockKind::AcaciaSapling
            | BlockKind::CherrySapling | BlockKind::DarkOakSapling | BlockKind::PaleOakSapling | BlockKind::PoplarSapling => PlacementFamily::Sapling,
        BlockKind::Scaffolding => PlacementFamily::Scaffolding,
        BlockKind::SculkCatalyst => PlacementFamily::SculkCatalyst,
        BlockKind::SculkSensor => PlacementFamily::SculkSensor,
        BlockKind::SculkShrieker => PlacementFamily::SculkShrieker,
        BlockKind::SeaPickle => PlacementFamily::SeaPickle,
        BlockKind::AcaciaShelf | BlockKind::BambooShelf | BlockKind::BirchShelf | BlockKind::CherryShelf | BlockKind::CrimsonShelf
            | BlockKind::DarkOakShelf | BlockKind::JungleShelf | BlockKind::MangroveShelf | BlockKind::OakShelf | BlockKind::PaleOakShelf
            | BlockKind::PoplarShelf | BlockKind::SpruceShelf | BlockKind::WarpedShelf => PlacementFamily::Shelf,
        BlockKind::ShulkerBox | BlockKind::WhiteShulkerBox | BlockKind::OrangeShulkerBox | BlockKind::MagentaShulkerBox | BlockKind::LightBlueShulkerBox
            | BlockKind::YellowShulkerBox | BlockKind::LimeShulkerBox | BlockKind::PinkShulkerBox | BlockKind::GrayShulkerBox | BlockKind::LightGrayShulkerBox
            | BlockKind::CyanShulkerBox | BlockKind::PurpleShulkerBox | BlockKind::BlueShulkerBox | BlockKind::BrownShulkerBox | BlockKind::GreenShulkerBox
            | BlockKind::RedShulkerBox | BlockKind::BlackShulkerBox => PlacementFamily::ShulkerBox,
        BlockKind::SkeletonSkull | BlockKind::WitherSkeletonSkull | BlockKind::ZombieHead | BlockKind::PlayerHead | BlockKind::CreeperHead
            | BlockKind::DragonHead | BlockKind::PiglinHead => PlacementFamily::Skull,
        BlockKind::WhiteWoolSlab | BlockKind::OrangeWoolSlab | BlockKind::MagentaWoolSlab | BlockKind::LightBlueWoolSlab | BlockKind::YellowWoolSlab
            | BlockKind::LimeWoolSlab | BlockKind::PinkWoolSlab | BlockKind::GrayWoolSlab | BlockKind::LightGrayWoolSlab | BlockKind::CyanWoolSlab
            | BlockKind::PurpleWoolSlab | BlockKind::BlueWoolSlab | BlockKind::BrownWoolSlab | BlockKind::GreenWoolSlab | BlockKind::RedWoolSlab
            | BlockKind::BlackWoolSlab | BlockKind::SnowBrickSlab | BlockKind::ResinBrickSlab | BlockKind::PrismarineSlab | BlockKind::PrismarineBrickSlab
            | BlockKind::DarkPrismarineSlab | BlockKind::PackedIceBrickSlab | BlockKind::OakSlab | BlockKind::SpruceSlab | BlockKind::BirchSlab
            | BlockKind::JungleSlab | BlockKind::AcaciaSlab | BlockKind::CherrySlab | BlockKind::DarkOakSlab | BlockKind::PaleOakSlab
            | BlockKind::MangroveSlab | BlockKind::PoplarSlab | BlockKind::BambooSlab | BlockKind::BambooMosaicSlab | BlockKind::StoneSlab
            | BlockKind::SandstoneSlab | BlockKind::CutSandstoneSlab | BlockKind::PetrifiedOakSlab | BlockKind::CobblestoneSlab | BlockKind::BrickSlab
            | BlockKind::StoneBrickSlab | BlockKind::MudBrickSlab | BlockKind::NetherBrickSlab | BlockKind::QuartzSlab | BlockKind::RedSandstoneSlab
            | BlockKind::CutRedSandstoneSlab | BlockKind::SmoothStoneSlab | BlockKind::PurpurSlab | BlockKind::WhiteConcreteSlab | BlockKind::OrangeConcreteSlab
            | BlockKind::MagentaConcreteSlab | BlockKind::LightBlueConcreteSlab | BlockKind::YellowConcreteSlab | BlockKind::LimeConcreteSlab | BlockKind::PinkConcreteSlab
            | BlockKind::GrayConcreteSlab | BlockKind::LightGrayConcreteSlab | BlockKind::CyanConcreteSlab | BlockKind::PurpleConcreteSlab | BlockKind::BlueConcreteSlab
            | BlockKind::BrownConcreteSlab | BlockKind::GreenConcreteSlab | BlockKind::RedConcreteSlab | BlockKind::BlackConcreteSlab | BlockKind::PolishedGraniteSlab
            | BlockKind::SmoothRedSandstoneSlab | BlockKind::MossyStoneBrickSlab | BlockKind::PolishedDioriteSlab | BlockKind::MossyCobblestoneSlab | BlockKind::EndStoneBrickSlab
            | BlockKind::SmoothSandstoneSlab | BlockKind::SmoothQuartzSlab | BlockKind::GraniteSlab | BlockKind::AndesiteSlab | BlockKind::RedNetherBrickSlab
            | BlockKind::PolishedAndesiteSlab | BlockKind::DioriteSlab | BlockKind::CrimsonSlab | BlockKind::WarpedSlab | BlockKind::BlackstoneSlab
            | BlockKind::PolishedBlackstoneBrickSlab | BlockKind::PolishedBlackstoneSlab | BlockKind::TuffSlab | BlockKind::PolishedTuffSlab | BlockKind::TuffBrickSlab
            | BlockKind::SulfurSlab | BlockKind::PolishedSulfurSlab | BlockKind::SulfurBrickSlab | BlockKind::CinnabarSlab | BlockKind::PolishedCinnabarSlab
            | BlockKind::CinnabarBrickSlab | BlockKind::CalciteSlab | BlockKind::PolishedCalciteSlab | BlockKind::PolishedCalciteBrickSlab | BlockKind::CutCopperSlab
            | BlockKind::ExposedCutCopperSlab | BlockKind::WeatheredCutCopperSlab | BlockKind::OxidizedCutCopperSlab | BlockKind::WaxedCutCopperSlab | BlockKind::WaxedExposedCutCopperSlab
            | BlockKind::WaxedWeatheredCutCopperSlab | BlockKind::WaxedOxidizedCutCopperSlab | BlockKind::CobbledDeepslateSlab | BlockKind::PolishedDeepslateSlab | BlockKind::DeepslateTileSlab
            | BlockKind::DeepslateBrickSlab => PlacementFamily::Slab,
        BlockKind::SmallDripleaf => PlacementFamily::SmallDripleaf,
        BlockKind::SnifferEgg => PlacementFamily::SnifferEgg,
        BlockKind::Snow => PlacementFamily::SnowLayer,
        BlockKind::GrassBlock | BlockKind::Podzol | BlockKind::Mycelium => PlacementFamily::Snowy,
        BlockKind::WhiteWoolStairs | BlockKind::OrangeWoolStairs | BlockKind::MagentaWoolStairs | BlockKind::LightBlueWoolStairs | BlockKind::YellowWoolStairs
            | BlockKind::LimeWoolStairs | BlockKind::PinkWoolStairs | BlockKind::GrayWoolStairs | BlockKind::LightGrayWoolStairs | BlockKind::CyanWoolStairs
            | BlockKind::PurpleWoolStairs | BlockKind::BlueWoolStairs | BlockKind::BrownWoolStairs | BlockKind::GreenWoolStairs | BlockKind::RedWoolStairs
            | BlockKind::BlackWoolStairs | BlockKind::OakStairs | BlockKind::CobblestoneStairs | BlockKind::SnowBrickStairs | BlockKind::BrickStairs
            | BlockKind::StoneBrickStairs | BlockKind::MudBrickStairs | BlockKind::ResinBrickStairs | BlockKind::NetherBrickStairs | BlockKind::SandstoneStairs
            | BlockKind::SpruceStairs | BlockKind::BirchStairs | BlockKind::JungleStairs | BlockKind::QuartzStairs | BlockKind::AcaciaStairs
            | BlockKind::CherryStairs | BlockKind::DarkOakStairs | BlockKind::PaleOakStairs | BlockKind::MangroveStairs | BlockKind::PoplarStairs
            | BlockKind::BambooStairs | BlockKind::BambooMosaicStairs | BlockKind::PrismarineStairs | BlockKind::PrismarineBrickStairs | BlockKind::DarkPrismarineStairs
            | BlockKind::PackedIceBrickStairs | BlockKind::RedSandstoneStairs | BlockKind::PurpurStairs | BlockKind::WhiteConcreteStairs | BlockKind::OrangeConcreteStairs
            | BlockKind::MagentaConcreteStairs | BlockKind::LightBlueConcreteStairs | BlockKind::YellowConcreteStairs | BlockKind::LimeConcreteStairs | BlockKind::PinkConcreteStairs
            | BlockKind::GrayConcreteStairs | BlockKind::LightGrayConcreteStairs | BlockKind::CyanConcreteStairs | BlockKind::PurpleConcreteStairs | BlockKind::BlueConcreteStairs
            | BlockKind::BrownConcreteStairs | BlockKind::GreenConcreteStairs | BlockKind::RedConcreteStairs | BlockKind::BlackConcreteStairs | BlockKind::PolishedGraniteStairs
            | BlockKind::SmoothRedSandstoneStairs | BlockKind::MossyStoneBrickStairs | BlockKind::PolishedDioriteStairs | BlockKind::MossyCobblestoneStairs | BlockKind::EndStoneBrickStairs
            | BlockKind::StoneStairs | BlockKind::SmoothSandstoneStairs | BlockKind::SmoothQuartzStairs | BlockKind::GraniteStairs | BlockKind::AndesiteStairs
            | BlockKind::RedNetherBrickStairs | BlockKind::PolishedAndesiteStairs | BlockKind::DioriteStairs | BlockKind::CrimsonStairs | BlockKind::WarpedStairs
            | BlockKind::BlackstoneStairs | BlockKind::PolishedBlackstoneBrickStairs | BlockKind::PolishedBlackstoneStairs | BlockKind::TuffStairs | BlockKind::PolishedTuffStairs
            | BlockKind::TuffBrickStairs | BlockKind::SulfurStairs | BlockKind::PolishedSulfurStairs | BlockKind::SulfurBrickStairs | BlockKind::CinnabarStairs
            | BlockKind::PolishedCinnabarStairs | BlockKind::CinnabarBrickStairs | BlockKind::CalciteStairs | BlockKind::PolishedCalciteStairs | BlockKind::PolishedCalciteBrickStairs
            | BlockKind::CutCopperStairs | BlockKind::ExposedCutCopperStairs | BlockKind::WeatheredCutCopperStairs | BlockKind::OxidizedCutCopperStairs | BlockKind::WaxedCutCopperStairs
            | BlockKind::WaxedExposedCutCopperStairs | BlockKind::WaxedWeatheredCutCopperStairs | BlockKind::WaxedOxidizedCutCopperStairs | BlockKind::CobbledDeepslateStairs | BlockKind::PolishedDeepslateStairs
            | BlockKind::DeepslateTileStairs | BlockKind::DeepslateBrickStairs => PlacementFamily::Stairs,
        BlockKind::OakSign | BlockKind::SpruceSign | BlockKind::BirchSign | BlockKind::AcaciaSign | BlockKind::CherrySign
            | BlockKind::JungleSign | BlockKind::DarkOakSign | BlockKind::PaleOakSign | BlockKind::MangroveSign | BlockKind::PoplarSign
            | BlockKind::BambooSign | BlockKind::CrimsonSign | BlockKind::WarpedSign => PlacementFamily::StandingSign,
        BlockKind::StructureBlock | BlockKind::TestBlock => PlacementFamily::StructureBlock,
        BlockKind::TallSeagrass | BlockKind::Sunflower | BlockKind::Lilac | BlockKind::RoseBush | BlockKind::Peony
            | BlockKind::TallGrass | BlockKind::LargeFern | BlockKind::PitcherPlant => PlacementFamily::TallPlant,
        BlockKind::Target => PlacementFamily::Target,
        BlockKind::Torch | BlockKind::SoulTorch | BlockKind::CopperTorch => PlacementFamily::Torch,
        BlockKind::OakTrapdoor | BlockKind::SpruceTrapdoor | BlockKind::BirchTrapdoor | BlockKind::JungleTrapdoor | BlockKind::AcaciaTrapdoor
            | BlockKind::CherryTrapdoor | BlockKind::DarkOakTrapdoor | BlockKind::PaleOakTrapdoor | BlockKind::MangroveTrapdoor | BlockKind::PoplarTrapdoor
            | BlockKind::BambooTrapdoor | BlockKind::IronTrapdoor | BlockKind::CrimsonTrapdoor | BlockKind::WarpedTrapdoor | BlockKind::CopperTrapdoor
            | BlockKind::ExposedCopperTrapdoor | BlockKind::WeatheredCopperTrapdoor | BlockKind::OxidizedCopperTrapdoor | BlockKind::WaxedCopperTrapdoor | BlockKind::WaxedExposedCopperTrapdoor
            | BlockKind::WaxedWeatheredCopperTrapdoor | BlockKind::WaxedOxidizedCopperTrapdoor => PlacementFamily::Trapdoor,
        BlockKind::TrialSpawner => PlacementFamily::TrialSpawner,
        BlockKind::Tripwire => PlacementFamily::Tripwire,
        BlockKind::TripwireHook => PlacementFamily::TripwireHook,
        BlockKind::TurtleEgg => PlacementFamily::TurtleEgg,
        BlockKind::Vault => PlacementFamily::Vault,
        BlockKind::Vine => PlacementFamily::Vine,
        BlockKind::SnowBrickWall | BlockKind::ResinBrickWall | BlockKind::CobblestoneWall | BlockKind::MossyCobblestoneWall | BlockKind::PackedIceBrickWall
            | BlockKind::BrickWall | BlockKind::PrismarineWall | BlockKind::RedSandstoneWall | BlockKind::MossyStoneBrickWall | BlockKind::GraniteWall
            | BlockKind::StoneBrickWall | BlockKind::MudBrickWall | BlockKind::NetherBrickWall | BlockKind::AndesiteWall | BlockKind::RedNetherBrickWall
            | BlockKind::SandstoneWall | BlockKind::EndStoneBrickWall | BlockKind::DioriteWall | BlockKind::BlackstoneWall | BlockKind::PolishedBlackstoneBrickWall
            | BlockKind::PolishedBlackstoneWall | BlockKind::TuffWall | BlockKind::PolishedTuffWall | BlockKind::TuffBrickWall | BlockKind::SulfurWall
            | BlockKind::PolishedSulfurWall | BlockKind::SulfurBrickWall | BlockKind::CinnabarWall | BlockKind::PolishedCinnabarWall | BlockKind::CinnabarBrickWall
            | BlockKind::CalciteWall | BlockKind::PolishedCalciteWall | BlockKind::PolishedCalciteBrickWall | BlockKind::CobbledDeepslateWall | BlockKind::PolishedDeepslateWall
            | BlockKind::DeepslateTileWall | BlockKind::DeepslateBrickWall => PlacementFamily::Wall,
        BlockKind::WhiteWallBanner | BlockKind::OrangeWallBanner | BlockKind::MagentaWallBanner | BlockKind::LightBlueWallBanner | BlockKind::YellowWallBanner
            | BlockKind::LimeWallBanner | BlockKind::PinkWallBanner | BlockKind::GrayWallBanner | BlockKind::LightGrayWallBanner | BlockKind::CyanWallBanner
            | BlockKind::PurpleWallBanner | BlockKind::BlueWallBanner | BlockKind::BrownWallBanner | BlockKind::GreenWallBanner | BlockKind::RedWallBanner
            | BlockKind::BlackWallBanner => PlacementFamily::WallBanner,
        BlockKind::OakWallHangingSign | BlockKind::SpruceWallHangingSign | BlockKind::BirchWallHangingSign | BlockKind::AcaciaWallHangingSign | BlockKind::CherryWallHangingSign
            | BlockKind::JungleWallHangingSign | BlockKind::DarkOakWallHangingSign | BlockKind::PaleOakWallHangingSign | BlockKind::MangroveWallHangingSign | BlockKind::PoplarWallHangingSign
            | BlockKind::CrimsonWallHangingSign | BlockKind::WarpedWallHangingSign | BlockKind::BambooWallHangingSign => PlacementFamily::WallHangingSign,
        BlockKind::OakWallSign | BlockKind::SpruceWallSign | BlockKind::BirchWallSign | BlockKind::AcaciaWallSign | BlockKind::CherryWallSign
            | BlockKind::JungleWallSign | BlockKind::DarkOakWallSign | BlockKind::PaleOakWallSign | BlockKind::MangroveWallSign | BlockKind::PoplarWallSign
            | BlockKind::BambooWallSign | BlockKind::CrimsonWallSign | BlockKind::WarpedWallSign => PlacementFamily::WallSign,
        BlockKind::SkeletonWallSkull | BlockKind::WitherSkeletonWallSkull | BlockKind::ZombieWallHead | BlockKind::PlayerWallHead | BlockKind::CreeperWallHead
            | BlockKind::DragonWallHead | BlockKind::PiglinWallHead => PlacementFamily::WallSkull,
        BlockKind::WallTorch | BlockKind::SoulWallTorch | BlockKind::CopperWallTorch => PlacementFamily::WallTorch,
        BlockKind::MangroveRoots | BlockKind::Barrier | BlockKind::Conduit | BlockKind::CopperGrate | BlockKind::ExposedCopperGrate
            | BlockKind::WeatheredCopperGrate | BlockKind::OxidizedCopperGrate | BlockKind::WaxedCopperGrate | BlockKind::WaxedExposedCopperGrate | BlockKind::WaxedWeatheredCopperGrate
            | BlockKind::WaxedOxidizedCopperGrate | BlockKind::HeavyCore => PlacementFamily::WaterloggedPlain,
        BlockKind::LightWeightedPressurePlate | BlockKind::HeavyWeightedPressurePlate => PlacementFamily::WeightedPressurePlate,
    }
}
