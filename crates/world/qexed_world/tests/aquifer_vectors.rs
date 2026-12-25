use qexed_world::data::VanillaData;
use qexed_world::density::SamplerContext;
use qexed_world::generator::aquifer::{AIR, Aquifer, SOLID};
use qexed_world::generator::settings::FluidStatus;

#[test]
fn disabled_aquifer_uses_the_global_fluid_picker() {
    let data = VanillaData::bundled().expect("bundled vanilla data");
    let water = data.blocks.require_default("minecraft:water");
    let lava = data.blocks.require_default("minecraft:lava");
    let picker: Box<dyn Fn(i32, i32, i32) -> FluidStatus> = Box::new(move |_x, y, _z| {
        if y < 32 {
            FluidStatus {
                fluid_level: 32,
                fluid_type: lava,
            }
        } else {
            FluidStatus {
                fluid_level: 64,
                fluid_type: water,
            }
        }
    });
    let mut aquifer = Aquifer::disabled(picker, water, lava);
    let mut ctx = SamplerContext::new();

    assert_eq!(
        aquifer.compute_substance(0, 2, 0, -1.0, &mut ctx),
        Some(lava)
    );
    assert_eq!(
        aquifer.compute_substance(0, 40, 0, -1.0, &mut ctx),
        Some(water)
    );
    assert_eq!(aquifer.compute_substance(0, 64, 0, -1.0, &mut ctx), AIR);
    assert_eq!(aquifer.compute_substance(0, 40, 0, 0.1, &mut ctx), SOLID);
    assert!(!aquifer.should_schedule_fluid_update);
}
