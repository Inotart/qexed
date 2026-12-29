package qexed.bridge;

import java.util.List;
import org.bukkit.command.Command;
import org.bukkit.command.CommandExecutor;
import org.bukkit.command.CommandSender;
import org.bukkit.command.PluginCommand;
import org.bukkit.command.TabCompleter;
import org.bukkit.plugin.Plugin;

/** Bridge-owned command registered from plugin.yml commands. */
public final class BridgeCommand extends PluginCommand implements CommandExecutor {
    private final Plugin plugin;
    private final TabCompleter tabCompleter;

    public BridgeCommand(Plugin plugin, String name, CommandExecutor executor, TabCompleter tabCompleter) {
        super(name);
        setPlugin(plugin);
        this.plugin = plugin;
        this.tabCompleter = tabCompleter;
        setExecutor(executor);
        setTabCompleter(tabCompleter);
    }

    @Override public Plugin getPlugin() { return plugin; }

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        return super.execute(sender, label, args);
    }

    @Override
    public boolean execute(CommandSender sender, String commandLabel, String[] args) {
        if (!getPermission().isEmpty() && sender != null && !sender.hasPermission(getPermission())) {
            sender.sendMessage("You do not have permission to do that.");
            return true;
        }
        return super.execute(sender, commandLabel, args);
    }

    @Override
    public List<String> tabComplete(CommandSender sender, String alias, String[] args) {
        return super.tabComplete(sender, alias, args);
    }
}
