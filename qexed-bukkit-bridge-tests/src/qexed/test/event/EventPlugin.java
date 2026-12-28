package qexed.test.event;

import java.nio.charset.StandardCharsets;
import org.bukkit.command.Command;
import org.bukkit.command.CommandSender;
import org.bukkit.entity.Player;
import org.bukkit.event.EventHandler;
import org.bukkit.event.EventPriority;
import org.bukkit.event.Listener;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.player.AsyncPlayerChatEvent;
import org.bukkit.event.player.PlayerCommandPreprocessEvent;
import org.bukkit.event.player.PlayerDeathEvent;
import org.bukkit.plugin.java.JavaPlugin;
import org.bukkit.plugin.messaging.PluginMessageListener;

/** Event/command/plugin-message test plugin with multiple priorities and cancellation. */
public final class EventPlugin extends JavaPlugin implements Listener, PluginMessageListener {
    private static final String CHANNEL = "qexed:test";
    private int chats;
    private int breaks;
    private int attacks;
    private int deaths;
    private int messages;
    private int commands;

    @Override
    public void onEnable() {
        getServer().getPluginManager().registerEvents(this, this);
        getServer().getMessenger().registerIncomingPluginChannel(this, CHANNEL, this);
        getServer().getMessenger().registerOutgoingPluginChannel(this, CHANNEL);
        getLogger().info("onEnable channel=" + CHANNEL);
    }

    @Override
    public void onDisable() {
        getLogger().info("onDisable chats=" + chats + " breaks=" + breaks
                + " attacks=" + attacks + " deaths=" + deaths + " messages=" + messages);
    }

    @EventHandler(priority = EventPriority.HIGH, ignoreCancelled = true)
    public void onChat(AsyncPlayerChatEvent event) {
        chats++;
        if (event.getMessage().contains("badword")) {
            event.setMessage(event.getMessage().replace("badword", "***"));
        }
    }

    @EventHandler
    public void onCommandPreprocess(PlayerCommandPreprocessEvent event) {
        commands++;
    }

    @EventHandler
    public void onBlockBreak(BlockBreakEvent event) {
        breaks++;
        if (event.getBlock().getType() == org.bukkit.Material.STONE) {
            event.setCancelled(true);
        }
    }

    @EventHandler
    public void onAttack(EntityDamageByEntityEvent event) {
        attacks++;
        if (event.getDamage() > 10.0) event.setDamage(10.0);
    }

    @EventHandler
    public void onDeath(PlayerDeathEvent event) {
        deaths++;
        event.setDeathMessage("RIP " + event.getEntity().getName());
    }

    @Override
    public void onPluginMessageReceived(String channel, Player player, byte[] data) {
        messages++;
        String text = new String(data, StandardCharsets.UTF_8);
        if (channel.equals(CHANNEL) && text.startsWith("PING")) {
            player.sendPluginMessage(this, CHANNEL, "PONG".getBytes(StandardCharsets.UTF_8));
        }
    }

    @Override
    public boolean onCommand(CommandSender sender, Command command, String label, String[] args) {
        if (!command.getName().equalsIgnoreCase("tbevent")) return false;
        sender.sendMessage("TB_EVENT:" + chats + "," + breaks + "," + attacks + "," + deaths + "," + messages + "," + commands);
        return true;
    }
}
