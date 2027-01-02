// Headless extractor for qexed_item. Compiled and invoked by tools/gen_items.py
// against joined-26.4.1.jar. Writes the raw item facts as JSON to argv[0].
//
// The game is bootstrapped just far enough to run the vanilla item component
// initializers; every value written here comes from the official 26.4.1 classes
// and data files, never from hand-maintained tables.

import com.google.gson.Gson;
import com.google.gson.GsonBuilder;
import com.google.gson.JsonArray;
import com.google.gson.JsonElement;
import com.google.gson.JsonNull;
import com.google.gson.JsonObject;

import net.minecraft.SharedConstants;
import net.minecraft.core.Holder;
import net.minecraft.core.HolderLookup;
import net.minecraft.core.HolderSet;
import net.minecraft.core.Registry;
import net.minecraft.core.RegistryAccess;
import net.minecraft.core.component.DataComponentInitializers;
import net.minecraft.core.component.DataComponentMap;
import net.minecraft.core.component.DataComponents;
import net.minecraft.core.registries.BuiltInRegistries;
import net.minecraft.data.registries.VanillaRegistries;
import net.minecraft.resources.Identifier;
import net.minecraft.resources.ResourceKey;
import net.minecraft.server.Bootstrap;
import net.minecraft.server.packs.PackType;
import net.minecraft.server.packs.repository.ServerPacksSource;
import net.minecraft.server.packs.resources.MultiPackResourceManager;
import net.minecraft.tags.TagKey;
import net.minecraft.tags.TagLoader;
import net.minecraft.world.entity.EquipmentSlot;
import net.minecraft.world.entity.ai.attributes.AttributeModifier;
import net.minecraft.world.food.FoodProperties;
import net.minecraft.world.item.component.Consumable;
import net.minecraft.world.item.CreativeModeTabs;
import net.minecraft.world.item.Item;
import net.minecraft.world.item.ItemStackTemplate;
import net.minecraft.world.item.JukeboxPlayable;
import net.minecraft.world.item.Rarity;
import net.minecraft.world.item.alchemy.PotionContents;
import net.minecraft.world.item.component.BlocksAttacks;
import net.minecraft.world.item.component.CookingFuel;
import net.minecraft.world.item.component.DamageResistant;
import net.minecraft.world.item.equipment.Equippable;
import net.minecraft.world.item.component.InstrumentComponent;
import net.minecraft.world.item.component.ItemAttributeModifiers;
import net.minecraft.world.item.enchantment.Repairable;
import net.minecraft.world.item.component.Tool;
import net.minecraft.world.item.component.UseCooldown;
import net.minecraft.world.item.component.UseRemainder;
import net.minecraft.world.item.component.Weapon;
import net.minecraft.world.item.enchantment.Enchantable;
import net.minecraft.world.flag.FeatureFlags;
import net.minecraft.world.item.CreativeModeTab;

import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

public final class ItemDump {
    private static final Pattern RESOURCE_KEY = Pattern.compile("ResourceKey\\[[^/]+ / ([^\\]]+)\\]");

    private ItemDump() {}

    private static String keyOf(Holder<?> holder) {
        return holder.unwrapKey().map(k -> k.identifier().toString()).orElse("");
    }

    private static JsonObject holderSetJson(HolderSet<?> set) {
        JsonObject out = new JsonObject();
        if (set == null) {
            return out;
        }
        Optional<? extends TagKey<?>> tag = set.unwrapKey();
        if (tag.isPresent()) {
            out.addProperty("tag", tag.get().location().toString());
        } else {
            JsonArray items = new JsonArray();
            for (Holder<?> holder : set) {
                items.add(keyOf(holder));
            }
            out.add("items", items);
        }
        return out;
    }

    private static String optionalKey(Holder<?> holder) {
        if (holder == null) {
            return null;
        }
        String key = keyOf(holder);
        return key.isEmpty() ? null : key;
    }

    private static String optionalSound(Optional<? extends Holder<?>> holder) {
        if (holder == null || holder.isEmpty()) {
            return null;
        }
        String key = keyOf(holder.get());
        return key.isEmpty() ? null : key;
    }

    private static String optionalResourceKey(Optional<? extends ResourceKey<?>> key) {
        if (key == null || key.isEmpty()) {
            return null;
        }
        return key.get().identifier().toString();
    }

    private static String providerKey(Object value) {
        if (value == null) {
            return null;
        }
        Matcher m = RESOURCE_KEY.matcher(value.toString());
        return m.find() ? m.group(1) : null;
    }

    private static JsonElement nullable(String value) {
        return value == null ? JsonNull.INSTANCE : new com.google.gson.JsonPrimitive(value);
    }

    private static <T> JsonArray registryKeys(Registry<T> registry) {
        JsonArray out = new JsonArray();
        for (int id = 0; id < registry.size(); id++) {
            T value = registry.byId(id);
            if (value == null) {
                out.add(JsonNull.INSTANCE);
            } else {
                out.add(registry.getResourceKey(value)
                        .map(k -> (JsonElement) new com.google.gson.JsonPrimitive(k.identifier().toString()))
                        .orElse(JsonNull.INSTANCE));
            }
        }
        return out;
    }

    private static JsonObject foodJson(FoodProperties food) {
        JsonObject out = new JsonObject();
        out.addProperty("nutrition", food.nutrition());
        out.addProperty("saturation", Float.toString(food.saturation()));
        out.addProperty("can_always_eat", food.canAlwaysEat());
        return out;
    }

    private static JsonObject consumableJson(Consumable consumable) {
        JsonObject out = new JsonObject();
        out.addProperty("consume_seconds", Float.toString(consumable.consumeSeconds()));
        out.addProperty("animation", consumable.animation().getSerializedName());
        out.add("sound", nullable(optionalSound(consumable.sound())));
        out.addProperty("has_consume_particles", consumable.hasConsumeParticles());
        out.addProperty("effect_count", consumable.onConsumeEffects().size());
        return out;
    }

    private static JsonObject toolJson(Tool tool) {
        JsonObject out = new JsonObject();
        JsonArray rules = new JsonArray();
        for (Tool.Rule rule : tool.rules()) {
            JsonObject r = new JsonObject();
            r.add("blocks", holderSetJson(rule.blocks()));
            if (rule.speed().isPresent()) {
                r.addProperty("speed", Float.toString(rule.speed().get()));
            } else {
                r.add("speed", JsonNull.INSTANCE);
            }
            if (rule.correctForDrops().isPresent()) {
                r.addProperty("correct_for_drops", rule.correctForDrops().get());
            } else {
                r.add("correct_for_drops", JsonNull.INSTANCE);
            }
            rules.add(r);
        }
        out.add("rules", rules);
        out.addProperty("default_mining_speed", Float.toString(tool.defaultMiningSpeed()));
        out.addProperty("damage_per_block", tool.damagePerBlock());
        out.addProperty("can_destroy_blocks_in_creative", tool.canDestroyBlocksInCreative());
        return out;
    }

    private static JsonObject weaponJson(Weapon weapon) {
        JsonObject out = new JsonObject();
        out.addProperty("item_damage_per_attack", weapon.itemDamagePerAttack());
        out.addProperty("disable_blocking_for_seconds", Float.toString(weapon.disableBlockingForSeconds()));
        return out;
    }

    private static JsonObject equippableJson(Equippable eq) {
        JsonObject out = new JsonObject();
        out.addProperty("slot", eq.slot().getSerializedName());
        out.add("equip_sound", nullable(optionalSound(eq.equipSound())));
        out.add("asset_id", nullable(optionalResourceKey(eq.assetId())));
        out.add("camera_overlay", nullable(eq.cameraOverlay().map(Identifier::toString).orElse(null)));
        if (eq.allowedEntities().isPresent()) {
            out.add("allowed_entities", holderSetJson(eq.allowedEntities().get()));
        } else {
            out.add("allowed_entities", JsonNull.INSTANCE);
        }
        out.addProperty("dispensable", eq.dispensable());
        out.addProperty("swappable", eq.swappable());
        out.addProperty("damage_on_hurt", eq.damageOnHurt());
        out.addProperty("equip_on_interact", eq.equipOnInteract());
        out.addProperty("can_be_sheared", eq.canBeSheared());
        out.add("shearing_sound", nullable(optionalSound(eq.shearingSound())));
        return out;
    }

    private static JsonArray attributeModifiersJson(ItemAttributeModifiers modifiers) {
        JsonArray arr = new JsonArray();
        for (ItemAttributeModifiers.Entry entry : modifiers.modifiers()) {
            JsonObject e = new JsonObject();
            e.addProperty("attribute", entry.attribute().getRegisteredName());
            AttributeModifier modifier = entry.modifier();
            e.addProperty("id", modifier.id().toString());
            e.addProperty("amount", Double.toString(modifier.amount()));
            e.addProperty("operation", modifier.operation().getSerializedName());
            e.addProperty("slot", entry.slot().getSerializedName());
            e.addProperty("display", entry.display().type().getSerializedName());
            arr.add(e);
        }
        return arr;
    }

    private static JsonObject repairableJson(Repairable repairable) {
        return holderSetJson(repairable.items());
    }

    private static JsonObject useRemainderJson(UseRemainder remainder) {
        ItemStackTemplate template = remainder.convertInto();
        JsonObject out = new JsonObject();
        out.addProperty("item", template.typeHolder().unwrapKey().map(k -> k.identifier().toString()).orElse(""));
        out.addProperty("count", template.count());
        return out;
    }

    private static JsonObject useCooldownJson(UseCooldown cooldown) {
        JsonObject out = new JsonObject();
        out.addProperty("seconds", Float.toString(cooldown.seconds()));
        out.add("group", nullable(cooldown.cooldownGroup().map(Identifier::toString).orElse(null)));
        return out;
    }

    private static void putCookingFuel(JsonObject item, DataComponentMap components, boolean brewing) {
        if (!brewing) {
            CookingFuel fuel = components.get(DataComponents.COOKING_FUEL);
            if (fuel != null) {
                JsonObject out = new JsonObject();
                out.add("burn_key", nullable(providerKey(fuel.burnTime())));
                out.add("speed_key", nullable(providerKey(fuel.speedMultiplier())));
                item.add("cooking_fuel", out);
            }
        } else {
            var fuel = components.get(DataComponents.BREWING_FUEL);
            if (fuel != null) {
                JsonObject out = new JsonObject();
                out.add("fuel_key", nullable(providerKey(fuel)));
                item.add("brewing_fuel", out);
            }
        }
    }

    private static JsonObject potionContentsJson(PotionContents contents) {
        JsonObject out = new JsonObject();
        out.add("potion", nullable(contents.potion().flatMap(Holder::unwrapKey)
                .map(k -> k.identifier().toString()).orElse(null)));
        out.add("custom_color", contents.customColor().isPresent()
                ? new com.google.gson.JsonPrimitive(contents.customColor().get())
                : JsonNull.INSTANCE);
        out.addProperty("custom_effect_count", contents.customEffects().size());
        out.add("custom_name", nullable(contents.customName().orElse(null)));
        return out;
    }

    private static JsonObject blocksAttacksJson(BlocksAttacks attacks) {
        JsonObject out = new JsonObject();
        out.addProperty("block_delay_seconds", Float.toString(attacks.blockDelaySeconds()));
        out.addProperty("disable_cooldown_scale", Float.toString(attacks.disableCooldownScale()));
        out.addProperty("damage_reduction_count", attacks.damageReductions().size());
        return out;
    }

    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            throw new IllegalArgumentException("usage: ItemDump <output.json>");
        }
        SharedConstants.tryDetectVersion();
        Bootstrap.bootStrap();
        HolderLookup.Provider world = VanillaRegistries.createWorldLookup();
        HolderLookup.Provider reload = VanillaRegistries.createReloadableLookup(world);
        BuiltInRegistries.DATA_COMPONENT_INITIALIZERS.build(reload)
                .forEach(DataComponentInitializers.PendingComponents::apply);

        // Bind built-in tags (item/block/damage_type/...) as the server would.
        var pack = ServerPacksSource.createVanillaPackSource();
        var resources = new MultiPackResourceManager(
                PackType.SERVER_DATA,
                List.<net.minecraft.server.packs.PackResources>of(pack.fullResources()));
        RegistryAccess.Frozen access = RegistryAccess.fromRegistryOfRegistries(BuiltInRegistries.REGISTRY);
        TagLoader.loadTagsForExistingRegistries(resources, access)
                .forEach(net.minecraft.core.Registry.PendingTags::apply);

        JsonObject root = new JsonObject();
        root.addProperty("game_version", SharedConstants.getCurrentVersion().name());
        root.addProperty("item_count", BuiltInRegistries.ITEM.size());
        JsonArray items = new JsonArray();
        for (int id = 0; id < BuiltInRegistries.ITEM.size(); id++) {
            Item item = BuiltInRegistries.ITEM.byId(id);
            if (item == null) {
                continue;
            }
            ResourceKey<Item> key = BuiltInRegistries.ITEM.getResourceKey(item).orElseThrow();
            DataComponentMap components = item.components();
            JsonObject o = new JsonObject();
            o.addProperty("id", id);
            o.addProperty("name", key.identifier().toString());
            o.addProperty("class", item.getClass().getSimpleName());
            o.addProperty("stack_size", item.getDefaultMaxStackSize());

            Integer maxDamage = components.get(DataComponents.MAX_DAMAGE);
            o.add("max_damage", maxDamage == null ? JsonNull.INSTANCE : new com.google.gson.JsonPrimitive(maxDamage));
            Integer damage = components.get(DataComponents.DAMAGE);
            o.addProperty("damage", damage == null ? 0 : damage);
            Rarity rarity = components.get(DataComponents.RARITY);
            o.addProperty("rarity", (rarity == null ? Rarity.COMMON : rarity).getSerializedName());
            Boolean glint = components.get(DataComponents.ENCHANTMENT_GLINT_OVERRIDE);
            o.add("enchantment_glint_override", glint == null ? JsonNull.INSTANCE : new com.google.gson.JsonPrimitive(glint));

            DamageResistant resistant = components.get(DataComponents.DAMAGE_RESISTANT);
            if (resistant != null) {
                o.add("damage_resistant", holderSetJson(resistant.types()));
            } else {
                o.add("damage_resistant", JsonNull.INSTANCE);
            }

            FoodProperties food = components.get(DataComponents.FOOD);
            o.add("food", food == null ? JsonNull.INSTANCE : foodJson(food));
            Consumable consumable = components.get(DataComponents.CONSUMABLE);
            o.add("consumable", consumable == null ? JsonNull.INSTANCE : consumableJson(consumable));
            Tool tool = components.get(DataComponents.TOOL);
            o.add("tool", tool == null ? JsonNull.INSTANCE : toolJson(tool));
            Weapon weapon = components.get(DataComponents.WEAPON);
            o.add("weapon", weapon == null ? JsonNull.INSTANCE : weaponJson(weapon));
            Equippable equippable = components.get(DataComponents.EQUIPPABLE);
            o.add("equippable", equippable == null ? JsonNull.INSTANCE : equippableJson(equippable));
            ItemAttributeModifiers attributeModifiers = components.get(DataComponents.ATTRIBUTE_MODIFIERS);
            o.add("attribute_modifiers", attributeModifiers == null ? new JsonArray() : attributeModifiersJson(attributeModifiers));

            Integer repairCost = components.get(DataComponents.REPAIR_COST);
            o.add("repair_cost", repairCost == null ? JsonNull.INSTANCE : new com.google.gson.JsonPrimitive(repairCost));
            Enchantable enchantable = components.get(DataComponents.ENCHANTABLE);
            o.add("enchantable", enchantable == null ? JsonNull.INSTANCE : new com.google.gson.JsonPrimitive(enchantable.value()));
            Repairable repairable = components.get(DataComponents.REPAIRABLE);
            o.add("repairable", repairable == null ? JsonNull.INSTANCE : repairableJson(repairable));
            o.addProperty("glider", components.get(DataComponents.GLIDER) != null);
            o.addProperty("death_protection", components.get(DataComponents.DEATH_PROTECTION) != null);
            o.addProperty("stored_enchantments", components.get(DataComponents.STORED_ENCHANTMENTS) != null);

            UseRemainder remainder = components.get(DataComponents.USE_REMAINDER);
            o.add("use_remainder", remainder == null ? JsonNull.INSTANCE : useRemainderJson(remainder));
            UseCooldown cooldown = components.get(DataComponents.USE_COOLDOWN);
            o.add("use_cooldown", cooldown == null ? JsonNull.INSTANCE : useCooldownJson(cooldown));
            putCookingFuel(o, components, false);
            putCookingFuel(o, components, true);

            BlocksAttacks attacks = components.get(DataComponents.BLOCKS_ATTACKS);
            o.add("blocks_attacks", attacks == null ? JsonNull.INSTANCE : blocksAttacksJson(attacks));
            PotionContents potion = components.get(DataComponents.POTION_CONTENTS);
            o.add("potion_contents", potion == null ? JsonNull.INSTANCE : potionContentsJson(potion));

            InstrumentComponent instrument = components.get(DataComponents.INSTRUMENT);
            o.add("instrument", nullable(instrument == null ? null : optionalKey(instrument.instrument())));
            JukeboxPlayable playable = components.get(DataComponents.JUKEBOX_PLAYABLE);
            o.add("jukebox_song", nullable(playable == null ? null : optionalKey(playable.song())));
            o.addProperty("component_count", components.size());
            items.add(o);
        }
        root.add("items", items);
        // Registry orders formerly sourced from official/26.4.1.json are exported from
        // the same authoritative 26.4.1 jar via BuiltInRegistries (same source, zero drift).
        JsonObject official = new JsonObject();
        official.add("items", registryKeys(BuiltInRegistries.ITEM));
        official.add("entities", registryKeys(BuiltInRegistries.ENTITY_TYPE));
        official.add("attributes", registryKeys(BuiltInRegistries.ATTRIBUTE));
        official.add("creative_mode_tab", registryKeys(BuiltInRegistries.CREATIVE_MODE_TAB));
        official.add("potions", registryKeys(BuiltInRegistries.POTION));
        official.add("data_component_type", registryKeys(BuiltInRegistries.DATA_COMPONENT_TYPE));
        root.add("official", official);
        // Keep CreativeModeTabs initialized for consistency with the client runtime;
        // tab membership is not extracted yet (see README "未覆盖项").
        CreativeModeTabs.tabs();

        Gson gson = new GsonBuilder().disableHtmlEscaping().setPrettyPrinting().create();
        Path out = Path.of(args[0]);
        Files.writeString(out, gson.toJson(root), StandardCharsets.UTF_8);
    }
}

