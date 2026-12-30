package org.bukkit.command;

import java.util.List;

/** Anything that can receive chat/messages, including players and console. */
public interface CommandSender {
    void sendMessage(String message);
    void sendMessage(String[] messages);
    default void sendMessage(net.kyori.adventure.text.Component message) {
        if (message != null) sendMessage(message.toString());
    }
    String getName();
    boolean isOp();
    boolean hasPermission(String permission);
    org.bukkit.Server getServer();
}
