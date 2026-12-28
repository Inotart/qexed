package org.bukkit.command;

import java.util.List;

/** Anything that can receive chat/messages, including players and console. */
public interface CommandSender {
    void sendMessage(String message);
    void sendMessage(String[] messages);
    String getName();
    boolean isOp();
    boolean hasPermission(String permission);
    org.bukkit.Server getServer();
}
