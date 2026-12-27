package qexed.test.chat;

import org.bukkit.command.Command;
import org.bukkit.command.CommandSender;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.player.AsyncPlayerChatEvent;
import org.bukkit.plugin.java.JavaPlugin;

/** Config-driven chat filter plugin: tests getConfig/reloadConfig/saveConfig roundtrip. */
public final class ChatFilterPlugin extends JavaPlugin implements Listener {
    private int filtered;

    @Override
    public void onEnable() {
        reloadConfig();
        getServer().getPluginManager().registerEvents(this, this);
        getLogger().info("onEnable blocked-word=" + getConfig().getString("blocked-word", ""));
    }

    @Override
    public void onDisable() {
        getLogger().info("onDisable filtered=" + filtered);
    }

    @EventHandler(priority = EventPriority.HIGHEST)
    public void onChat(AsyncPlayerChatEvent event) {
        if (!getConfig().getBoolean("enabled", false)) return;
        String blocked = getConfig().getString("blocked-word", "");
        if (blocked.isEmpty() || !event.getMessage().contains(blocked)) return;
        filtered++;
        event.setMessage(getConfig().getString("replacement", "[blocked]"));
        getConfig().set("filtered-count", filtered);
        saveConfig();
    }

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        if (!command.getName().equalsIgnoreCase("tbfilter")) return false;
        if (args.length > 0 && args[0].equalsIgnoreCase("reload")) reloadConfig();
        if (args.length > 0 && args[0].equalsIgnoreCase("save")) saveConfig();
        sender.sendMessage("TB_FILTER:" + getConfig().getString("blocked-word", "")
                + ":" + filtered + ":" + getConfig().getBoolean("enabled", false));
        return true;
    }
}
