package io.papermc.paper.event.player;

import org.bukkit.event.Event;
import org.bukkit.event.HandlerList;

/** Minimal bridge event: PlayerTradeEvent. */
public class PlayerTradeEvent extends Event {
    private static final HandlerList HANDLERS = new HandlerList();
    private final org.bukkit.entity.Player player;
    private final Object merchant;
    private final Object tradeOffer;
    public PlayerTradeEvent(org.bukkit.entity.Player player, Object merchant, Object tradeOffer) {
        this.player = player;
        this.merchant = merchant;
        this.tradeOffer = tradeOffer;
    }
    public org.bukkit.entity.Player getPlayer() { return player; }
    public Object getMerchant() { return merchant; }
    public Object getTradeOffer() { return tradeOffer; }
    public static HandlerList getHandlerList() { return HANDLERS; }
    @Override public HandlerList getHandlers() { return HANDLERS; }
}
