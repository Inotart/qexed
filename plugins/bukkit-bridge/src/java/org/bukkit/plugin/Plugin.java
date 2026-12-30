package org.bukkit.plugin;

import java.util.logging.Logger;
import org.bukkit.Server;

/** Minimal Plugin contract. */
public interface Plugin {
    PluginDescriptionFile getDescription();
    java.io.File getDataFolder();
    Logger getLogger();
    boolean isEnabled();
    Server getServer();
    String getName();
    default org.bukkit.configuration.file.FileConfiguration getConfig() { return null; }
    void onLoad();
    void onEnable();
    void onDisable();
}
