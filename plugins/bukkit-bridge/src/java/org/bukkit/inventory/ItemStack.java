package org.bukkit.inventory;

import org.bukkit.Material;

/** Minimal ItemStack value object for third-party jar loading. */
public class ItemStack {
    private Material type;
    private int amount;
    private short durability;

    public ItemStack(Material type) { this(type, 1); }
    public ItemStack(Material type, int amount) { this(type, amount, (short) 0); }
    public ItemStack(Material type, int amount, short durability) {
        this.type = type == null ? Material.AIR : type;
        this.amount = amount;
        this.durability = durability;
    }

    public Material getType() { return type; }
    public void setType(Material type) { this.type = type == null ? Material.AIR : type; }
    public int getAmount() { return amount; }
    public void setAmount(int amount) { this.amount = amount; }
    public short getDurability() { return durability; }
    public void setDurability(short durability) { this.durability = durability; }
    public boolean isEmpty() { return type == Material.AIR || amount <= 0; }
    public int getMaxStackSize() { return 64; }
    public ItemStack clone() { return new ItemStack(type, amount, durability); }
    public boolean isSimilar(ItemStack other) {
        return other != null && type == other.type && durability == other.durability;
    }
    public boolean equals(Object other) {
        return other instanceof ItemStack stack && isSimilar(stack) && amount == stack.amount;
    }
    public int hashCode() { return java.util.Objects.hash(type, amount, durability); }
}
