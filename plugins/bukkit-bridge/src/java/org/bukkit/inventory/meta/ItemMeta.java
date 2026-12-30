package org.bukkit.inventory.meta;

import java.util.List;
import org.bukkit.enchantments.Enchantment;

/** Minimal ItemMeta contract. */
public interface ItemMeta extends Cloneable {
    boolean hasDisplayName();
    String getDisplayName();
    void setDisplayName(String name);
    boolean hasLore();
    List<String> getLore();
    void setLore(List<String> lore);
    boolean hasEnchant(Enchantment enchantment);
    int getEnchantLevel(Enchantment enchantment);
    boolean addEnchant(Enchantment enchantment, int level, boolean ignoreLevelRestriction);
    ItemMeta clone();
}
