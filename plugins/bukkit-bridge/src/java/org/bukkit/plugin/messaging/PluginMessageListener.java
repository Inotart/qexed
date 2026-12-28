package org.bukkit.plugin.messaging;

import java.util.Set;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;

/** Callback for incoming plugin channel messages. */
public interface PluginMessageListener {
    void onPluginMessageReceived(String channel, Player player, byte[] message);
}
