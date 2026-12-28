package org.bukkit.command;

import org.bukkit.plugin.Plugin;

/** Plugin-owned command (bridge-owned implementation). */
public interface PluginCommand extends CommandExecutor {
    Plugin getPlugin();
}
