package org.bukkit.command;

import org.bukkit.plugin.Plugin;

/** Bukkit PluginCommand class (Paper-compatible descriptor). */
public class PluginCommand extends Command implements CommandExecutor {
    private Plugin plugin;

    protected PluginCommand(String name) { super(name); }

    public Plugin getPlugin() { return plugin; }

    public void setPlugin(Plugin plugin) { this.plugin = plugin; }

    @Override public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        return false;
    }
}
