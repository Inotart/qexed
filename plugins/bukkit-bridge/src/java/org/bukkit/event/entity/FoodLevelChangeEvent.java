package org.bukkit.event.entity;

import org.bukkit.entity.Entity;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;
import org.bukkit.inventory.ItemStack;

/** Minimal bridge event: FoodLevelChangeEvent. */
public class FoodLevelChangeEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Entity entity;
    private int foodLevel;
    public FoodLevelChangeEvent(Entity entity, int foodLevel) {
        this.entity = entity;
        this.foodLevel = foodLevel;
    }
    public Entity getEntity() { return entity; }
    public int getFoodLevel() { return foodLevel; }
    public void setFoodLevel(int foodLevel) { this.foodLevel = foodLevel; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
