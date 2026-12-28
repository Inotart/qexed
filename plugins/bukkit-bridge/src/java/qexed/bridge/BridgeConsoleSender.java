package qexed.bridge;

import org.bukkit.Bukkit;
import org.bukkit.Server;
import org.bukkit.command.ConsoleCommandSender;

/** Console sender backed by bridge logs/actions. */
public final class BridgeConsoleSender implements ConsoleCommandSender {
    private final Bridge bridge;

    public BridgeConsoleSender(Bridge bridge) { this.bridge = bridge; }

    @Override public void sendMessage(String message) { bridge.systemMessage("[CONSOLE] " + message); }
    @Override public void sendMessage(String[] messages) {
        if (messages != null) for (String message : messages) sendMessage(message);
    }
    @Override public String getName() { return "CONSOLE"; }
    @Override public boolean isOp() { return true; }
    @Override public boolean hasPermission(String permission) { return true; }
    @Override public Server getServer() { return Bukkit.getServer(); }
}
