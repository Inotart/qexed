//! `entityInside`, `stepOn`, `fallOn`, `onProjectileHit`, `onExplosionHit`.
//!
//! Constants come directly from `joined-26.4.1.jar` bytecode (see `CactusBlock`,
//! `SweetBerryBushBlock`, `MagmaBlock`, `SlimeBlock`, `HoneyBlock`, `HayBlock`,
//! `PowderSnowBlock`, `WebBlock`, `BubbleColumnBlock`, `CampfireBlock`,
//! `BaseFireBlock`, `TargetBlock`, `DoorBlock.onExplosionHit`, ...) and are
//! cross-checked against the English/Chinese Wiki ZIM.

use crate::generated::{BlockKind, Facing, Prop, Value};
use crate::generated::states::BlockState;
use crate::traits::BlockWorldView;

use super::classify::{InteractionFamily, family};
use super::outcome::*;

fn b(state: BlockState, prop: Prop) -> bool {
    matches!(state.get(prop), Some(Value::True))
}

fn num(state: BlockState, prop: Prop) -> u8 {
    state.get(prop).and_then(Value::as_u8).unwrap_or(0)
}

const fn set_fire(ticks: u16) -> Effect {
    Effect::SetFire { ticks }
}

const fn damage(source: DamageSource, amount: f32, interval_ticks: u16) -> Effect {
    Effect::Damage { source, amount, interval_ticks }
}

/// Vanilla `BlockBehaviour.entityInside`.
pub fn entity_inside<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
) -> EntityEffects {
    use InteractionFamily as F;
    let kind = state.kind();
    match family(kind) {
        F::Cactus | F::CactusFlower => EntityEffects::with(
            damage(DamageSource::Cactus, 1.0, 1),
        ).push(Effect::DestroyDroppedItem),
        F::SweetBerryBush => {
            let mut out = EntityEffects::with(Effect::Slow { speed_factor: 0.8, jump_factor: 0.8 });
            if num(state, Prop::Age) >= 2 {
                out = out.push(damage(DamageSource::SweetBerryBush, 1.0, 1));
            }
            out
        }
        F::Fire => {
            let mut out = EntityEffects::with(Effect::ClearFreeze);
            if name_is_soul_fire(kind) {
                out = out.push(damage(DamageSource::SoulFire, 1.0, 20));
                out = out.push(set_fire(80));
            } else {
                out = out.push(damage(DamageSource::Fire, 1.0, 20));
                out = out.push(set_fire(160));
            }
            out
        }
        F::Campfire => {
            if b(state, Prop::Lit) {
                EntityEffects::with(damage(DamageSource::Campfire, 1.0, 20))
            } else {
                EntityEffects::EMPTY
            }
        }
        F::Liquid if kind == BlockKind::Lava => EntityEffects::with(Effect::ClearFreeze)
            .push(damage(DamageSource::Lava, 4.0, 20))
            .push(set_fire(300)),
        F::Cauldron => match kind {
            BlockKind::LavaCauldron => EntityEffects::with(Effect::ClearFreeze)
                .push(damage(DamageSource::Lava, 4.0, 20))
                .push(set_fire(300)),
            BlockKind::WaterCauldron | BlockKind::PowderSnowCauldron => {
                EntityEffects::with(Effect::Extinguish)
            }
            _ => EntityEffects::EMPTY,
        },
        F::PowderSnow => EntityEffects::with(Effect::Slow { speed_factor: 0.9, jump_factor: 1.0 })
            .push(Effect::Extinguish)
            .push(Effect::Freeze { ticks: 140 }),
        F::HoneyBlock => EntityEffects::with(Effect::Slow { speed_factor: 0.4, jump_factor: 0.5 })
            .push(Effect::Slide { speed_factor: 0.4, jump_factor: 0.5 }),
        F::Cobweb => EntityEffects::with(Effect::Slow { speed_factor: 0.25, jump_factor: 0.05 }),
        F::BubbleColumn => EntityEffects::with(Effect::Movement {
            kind: if b(state, Prop::Drag) { MovementKind::BubbleDown } else { MovementKind::BubbleUp },
            strength: 0.02,
        }),
        F::WitherRose => EntityEffects::with(damage(DamageSource::Wither, 2.0, 20))
            .push(Effect::WitherEffect),
        F::Eyeblossom => EntityEffects::with(Effect::PoisonBees).push(Effect::AngerBees),
        F::Frogspawn => EntityEffects::with(Effect::DestroyFrogspawn),
        F::LilyPad => EntityEffects::with(Effect::BreakLilyPad),
        F::BigDripleaf => {
            if b(state, Prop::Tilt) || state.get(Prop::Tilt) == Some(Value::Full) {
                EntityEffects::EMPTY
            } else {
                EntityEffects::with(Effect::TiltDripleaf)
            }
        }
        F::Crop if matches!(kind, BlockKind::PitcherCrop | BlockKind::TorchflowerCrop) => {
            EntityEffects::with(Effect::TrampleCrop)
        }
        F::PressurePlate | F::WeightedPressurePlate => {
            if b(state, Prop::Powered) {
                EntityEffects::with(Effect::TriggerRedstone { power: 15 })
            } else {
                EntityEffects::EMPTY
            }
        }
        F::Button => {
            let can_arrow = !matches!(kind.as_str(), "stone_button" | "polished_blackstone_button")
                || b(state, Prop::Powered);
            if can_arrow {
                EntityEffects::with(Effect::TriggerRedstone { power: 15 })
            } else {
                EntityEffects::EMPTY
            }
        }
        F::DetectorRail => EntityEffects::with(Effect::TriggerRedstone { power: 15 }),
        F::TripWire => {
            if b(state, Prop::Powered) {
                EntityEffects::with(Effect::TriggerRedstone { power: 15 })
            } else {
                EntityEffects::EMPTY
            }
        }
        F::Hopper => EntityEffects::with(Effect::AbsorbDroppedItem),
        F::Portal => EntityEffects::with(Effect::PortalTeleport {
            portal: match kind {
                BlockKind::NetherPortal => PortalKind::Nether,
                BlockKind::EndGateway => PortalKind::EndGateway,
                _ => PortalKind::End,
            },
        }),
        F::Ice => {
            // Slipperiness is encoded in generated BlockMeta.friction (0.98 for
            // ice, 0.989 for packed/blue ice); expose it here as a slide hint.
            let friction = crate::generated::meta(state.to_id()).friction;
            EntityEffects::with(Effect::Slide { speed_factor: friction, jump_factor: 1.0 })
        }
        _ => EntityEffects::EMPTY,
    }
}

/// Vanilla `BlockBehaviour.stepOn`.
pub fn step_on<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
    sneaking: bool,
) -> EntityEffects {
    use InteractionFamily as F;
    let kind = state.kind();
    match family(kind) {
        F::MagmaBlock => {
            if sneaking {
                EntityEffects::EMPTY
            } else {
                EntityEffects::with(damage(DamageSource::HotFloor, 1.0, 20))
            }
        }
        F::SlimeBlock => {
            if sneaking {
                EntityEffects::EMPTY
            } else {
                // SlimeBlock.stepOn: |vy| >= 0.1 -> (vx*0.4, -vy*0.2, vz*0.4),
                // otherwise (vx*0.2, 0, vz*0.2).
                EntityEffects::with(Effect::StepBounce { horizontal_factor: 0.4, vertical_factor: 0.2 })
            }
        }
        F::RedStoneOre => {
            if !sneaking {
                EntityEffects::with(Effect::LightRedstoneOre)
            } else {
                EntityEffects::EMPTY
            }
        }
        F::SculkSensor => EntityEffects::with(Effect::Vibrate { event: GameEvent::Step }),
        F::SculkShrieker => EntityEffects::with(Effect::SculkShriek),
        F::TurtleEgg => {
            if sneaking {
                EntityEffects::EMPTY
            } else {
                EntityEffects::with(Effect::BreakTurtleEgg)
            }
        }
        F::Crop | F::Farmland => EntityEffects::with(Effect::TrampleCrop),
        F::Ice => {
            let friction = crate::generated::meta(state.to_id()).friction;
            EntityEffects::with(Effect::Slide { speed_factor: friction, jump_factor: 1.0 })
        }
        _ => EntityEffects::EMPTY,
    }
}

/// Vanilla `BlockBehaviour.fallOn`.
pub fn fall_on<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
    fall_distance: f32,
) -> EntityEffects {
    use InteractionFamily as F;
    let kind = state.kind();
    match family(kind) {
        F::HayBlock | F::HoneyBlock => {
            EntityEffects::with(Effect::FallDamageMultiplier(0.2))
        }
        F::SlimeBlock => {
            EntityEffects::with(Effect::Bounce { restitution: 1.0 })
        }
        F::PowderSnow => EntityEffects::with(Effect::Slide { speed_factor: 1.0, jump_factor: 1.0 }),
        F::Farmland | F::TurtleEgg => {
            if fall_distance > 0.65 {
                EntityEffects::with(if kind == BlockKind::Farmland {
                    Effect::TrampleCrop
                } else {
                    Effect::BreakTurtleEgg
                })
            } else {
                EntityEffects::EMPTY
            }
        }
        F::DripstoneSpike => {
            if fall_distance > 1.0 {
                EntityEffects::with(damage(DamageSource::Fall, 2.0, 0))
            } else {
                EntityEffects::EMPTY
            }
        }
        F::Ice => {
            let friction = crate::generated::meta(state.to_id()).friction;
            EntityEffects::with(Effect::Slide { speed_factor: friction, jump_factor: 1.0 })
        }
        _ => EntityEffects::EMPTY,
    }
}

/// Vanilla `BlockBehaviour.onProjectileHit`.
pub fn on_projectile_hit<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
    _hit_face: Facing,
    projectile_on_fire: bool,
) -> ProjectileOutcome {
    use InteractionFamily as F;
    let kind = state.kind();
    match family(kind) {
        F::Bell => ProjectileOutcome {
            sound: Some(Sound::BellHit),
            effects: EntityEffects::with(Effect::RingBell),
            ..ProjectileOutcome::default()
        },
        F::TargetBlock => ProjectileOutcome {
            effects: EntityEffects::with(Effect::TriggerRedstone { power: 15 })
                .push(Effect::Vibrate { event: GameEvent::Hit }),
            ..ProjectileOutcome::default()
        },
        F::AmethystBlock => ProjectileOutcome {
            sound: Some(Sound::AmethystChime),
            effects: EntityEffects::with(Effect::Vibrate { event: GameEvent::Hit }),
            ..ProjectileOutcome::default()
        },
        F::Candle | F::CandleCake => {
            if projectile_on_fire && !b(state, Prop::Lit) {
                ProjectileOutcome::state(StateChange::here(Prop::Lit, Value::True))
            } else {
                ProjectileOutcome::default()
            }
        }
        F::Campfire => {
            if projectile_on_fire && !b(state, Prop::Lit) && !b(state, Prop::Waterlogged) {
                ProjectileOutcome::state(StateChange::here(Prop::Lit, Value::True))
            } else {
                ProjectileOutcome::default()
            }
        }
        F::BigDripleaf => ProjectileOutcome {
            sound: Some(Sound::BigDripleafTiltDown),
            ..ProjectileOutcome::state(StateChange::here(Prop::Tilt, Value::Full))
        },
        F::Tnt if projectile_on_fire => ProjectileOutcome {
            effects: EntityEffects::with(Effect::IgniteTnt),
            ..ProjectileOutcome::default()
        },
        F::ChorusFlower | F::DripstoneSpike | F::DecoratedPot => ProjectileOutcome {
            break_block: true,
            ..ProjectileOutcome::default()
        },
        _ => ProjectileOutcome::default(),
    }
}

/// Vanilla `BlockBehaviour.onExplosionHit` (wind-charge / explosion triggers).
pub fn on_explosion_hit<W: BlockWorldView>(
    state: BlockState,
    _world: &W,
    _pos: (i32, i32, i32),
    can_trigger_blocks: bool,
) -> Option<ExplosionOutcome> {
    use InteractionFamily as F;
    let kind = state.kind();
    let name = kind.as_str();
    if !can_trigger_blocks {
        return None;
    }
    match family(kind) {
        F::Door if !b(state, Prop::Half)
            && !name.contains("iron_door") && !name.contains("copper_door") =>
        {
            Some(ExplosionOutcome {
                state_changes: [StateChange::here(Prop::Open, Value::True); 2],
                change_count: 1,
                sound: Some(Sound::WoodenDoorOpen),
                ..ExplosionOutcome::default()
            })
        }
        F::Trapdoor if !name.contains("iron_trapdoor") && !name.contains("copper_trapdoor") => {
            Some(ExplosionOutcome {
                state_changes: [StateChange::here(Prop::Open, bool_to_value(!b(state, Prop::Open))); 2],
                change_count: 1,
                ..ExplosionOutcome::default()
            })
        }
        F::FenceGate => Some(ExplosionOutcome {
            state_changes: [StateChange::here(Prop::Open, bool_to_value(!b(state, Prop::Open))); 2],
            change_count: 1,
            sound: Some(if b(state, Prop::Open) { Sound::FenceGateClose } else { Sound::FenceGateOpen }),
            ..ExplosionOutcome::default()
        }),
        F::Button => Some(ExplosionOutcome {
            state_changes: [StateChange::here(Prop::Powered, Value::True); 2],
            change_count: 1,
            ..ExplosionOutcome::default()
        }),
        F::Lever => Some(ExplosionOutcome {
            state_changes: [StateChange::here(Prop::Powered, bool_to_value(!b(state, Prop::Powered))); 2],
            change_count: 1,
            ..ExplosionOutcome::default()
        }),
        F::Bell => Some(ExplosionOutcome {
            sound: Some(Sound::BellHit),
            ..ExplosionOutcome::default()
        }),
        F::Beehive => Some(ExplosionOutcome {
            anger_bees: true,
            ..ExplosionOutcome::default()
        }),
        F::Candle | F::CandleCake if b(state, Prop::Lit) => Some(ExplosionOutcome {
            state_changes: [StateChange::here(Prop::Lit, Value::False); 2],
            change_count: 1,
            ..ExplosionOutcome::default()
        }),
        F::CreakingHeart => Some(ExplosionOutcome {
            remove_creaking_protector: true,
            ..ExplosionOutcome::default()
        }),
        _ => None,
    }
}

#[inline]
fn bool_to_value(v: bool) -> Value {
    if v { Value::True } else { Value::False }
}

#[inline]
fn name_is_soul_fire(kind: BlockKind) -> bool {
    kind == BlockKind::SoulFire
}
