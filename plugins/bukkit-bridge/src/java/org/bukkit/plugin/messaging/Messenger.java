package org.bukkit.plugin.messaging;

import java.util.Set;
import org.bukkit.plugin.Plugin;

/** Minimal Messenger contract for incoming/outgoing plugin channels. */
public interface Messenger {
    PluginMessageListenerRegistration registerIncomingPluginChannel(Plugin plugin, String channel, PluginMessageListener listener);
    void registerOutgoingPluginChannel(Plugin plugin, String channel);
    void unregisterIncomingPluginChannel(Plugin plugin, String channel, PluginMessageListener listener);
    void unregisterIncomingPluginChannel(Plugin plugin, String channel);
    void unregisterOutgoingPluginChannel(Plugin plugin, String channel);
    void unregisterOutgoingPluginChannel(Plugin plugin);
    boolean isIncomingChannelRegistered(Plugin plugin, String channel);
    boolean isOutgoingChannelRegistered(Plugin plugin, String channel);
    Set<String> getIncomingChannels();
    Set<String> getOutgoingChannels();
}
