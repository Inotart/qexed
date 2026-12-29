package org.bukkit.plugin.messaging;

import org.bukkit.plugin.Plugin;

/** Bukkit plugin messaging channel registration handle. */
public final class PluginMessageListenerRegistration {
    private final Plugin plugin;
    private final String channel;
    private final PluginMessageListener listener;

    public PluginMessageListenerRegistration(Plugin plugin, String channel, PluginMessageListener listener) {
        this.plugin = plugin;
        this.channel = channel;
        this.listener = listener;
    }

    public Plugin getPlugin() { return plugin; }
    public String getChannel() { return channel; }
    public PluginMessageListener getListener() { return listener; }
    public boolean isValid() {
        return plugin != null && plugin.getServer() != null
                && plugin.getServer().getMessenger().isIncomingChannelRegistered(plugin, channel);
    }
}
