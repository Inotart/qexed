package org.bukkit.event.block;

import java.util.List;
import org.bukkit.block.Block;
import org.bukkit.block.BlockState;
import org.bukkit.entity.Item;
import org.bukkit.entity.Player;
import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: BlockDropItemEvent. */
public class BlockDropItemEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final Block block;
    private final BlockState blockState;
    private final Player player;
    private final List<Item> items;

    public BlockDropItemEvent(Block block, BlockState blockState, Player player, List<Item> items) {
        this.block = block;
        this.blockState = blockState;
        this.player = player;
        this.items = items;
    }

    public Block getBlock() { return block; }
    public BlockState getBlockState() { return blockState; }
    public Player getPlayer() { return player; }
    public List<Item> getItems() { return items; }

    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
