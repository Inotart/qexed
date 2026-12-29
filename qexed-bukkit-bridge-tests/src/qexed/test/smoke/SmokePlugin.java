package qexed.test.smoke;

import org.bukkit.command.Command;
import org.bukkit.command.CommandSender;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.plugin.java.JavaPlugin;

/** Smoke test plugin: lifecycle, YAML config, join message and /tbping command. */
public final class SmokePlugin extends JavaPlugin implements Listener {
    private int joins;

    @Override
    public void onLoad() {
        getLogger().info("onLoad");
    }

    @Override
    public void onEnable() {
        saveDefaultConfig();
        reloadConfig();
        getConfig().set("loaded", true);
        saveConfig();
        getServer().getPluginManager().registerEvents(this, this);
        getLogger().info("onEnable greeting=" + getConfig().getString("greeting", "hello"));
    }

    @Override
    public void onDisable() {
        getLogger().info("onDisable joins=" + joins);
    }

    @EventHandler(priority = EventPriority.LOWEST)
    public void onJoin(PlayerJoinEvent event) {
        joins++;
        String greeting = getConfig().getString("greeting", "hello");
        event.setJoinMessage(greeting + ", " + event.getPlayer().getName());
    }

    @EventHandler
    public void onQuit(PlayerQuitEvent event) {
        event.setQuitMessage("bye " + event.getPlayer().getName());
    }

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        if (command.getName().equalsIgnoreCase("tbsched")) {
            scheduleProbe(sender);
            return true;
        }
        if (!command.getName().equalsIgnoreCase("tbping")) return false;
        String suffix = args.length > 0 ? String.join(" ", args) : "pong";
        sender.sendMessage("TB_PING:" + suffix);
        return true;
    }

    private int scheduledRuns;

    /** Exercises runTask / runTaskLater / runTaskTimer / cancelTask. */
    public void scheduleProbe(CommandSender sender) {
        getScheduler().runTask(this, () -> sender.sendMessage("TBSCHED:now"));
        getScheduler().runTaskLater(this, () -> sender.sendMessage("TBSCHED:later"), 2);
        org.bukkit.scheduler.BukkitTask[] timer = new org.bukkit.scheduler.BukkitTask[1];
        timer[0] = getScheduler().runTaskTimer(this, () -> {
            scheduledRuns++;
            sender.sendMessage("TBSCHED:timer:" + scheduledRuns);
            if (scheduledRuns >= 2 && timer[0] != null) timer[0].cancel();
        }, 1, 2);
    }
}
