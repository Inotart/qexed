package org.bukkit.entity;

import java.util.UUID;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.OfflinePlayer;
import org.bukkit.command.CommandSender;
import org.bukkit.plugin.Plugin;

/** Minimal Player handle backed by bridge ExternalPlayer state. */
public interface Player extends LivingEntity, CommandSender, OfflinePlayer {
    UUID getUniqueId();
    String getDisplayName();
    void setDisplayName(String name);
    GameMode getGameMode();
    boolean isOp();
    void setOp(boolean op);
    boolean hasPermission(String permission);
    void setPermission(String permission, boolean value);
    boolean performCommand(String command);
    void chat(String message);
    void sendPluginMessage(Plugin source, String channel, byte[] message);
    void sendTitle(String title, String subtitle);
    void sendActionBar(String message);
    void teleport(Location location);
    default boolean isGliding() { return false; }
    Spigot spigot();

    /** Spigot compatibility facade subset. */
    interface Spigot {
        String getLocale();
        void sendMessage(String message);
    }
}
