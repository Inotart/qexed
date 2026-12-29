package qexed.bridge;

import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;
import org.bukkit.plugin.messaging.Messenger;
import org.bukkit.plugin.messaging.PluginMessageListener;
import org.bukkit.plugin.messaging.PluginMessageListenerRegistration;

/** Plugin messaging channels: incoming via Notify(PluginMessage), outgoing via STATUS_PUSH(SendPluginMessage). */
public final class BridgeMessenger implements Messenger {
    private final Bridge bridge;
    private final Map<String, List<PluginMessageListener>> incoming = new LinkedHashMap<>();
    private final Map<String, Set<Plugin>> outgoing = new LinkedHashMap<>();

    public BridgeMessenger(Bridge bridge) { this.bridge = bridge; }

    @Override
    public PluginMessageListenerRegistration registerIncomingPluginChannel(Plugin plugin, String channel, PluginMessageListener listener) {
        if (plugin == null || channel == null || listener == null) return null;
        incoming.computeIfAbsent(channel, key -> new java.util.ArrayList<>()).add(listener);
        return new PluginMessageListenerRegistration(plugin, channel, listener);
    }

    @Override
    public void registerOutgoingPluginChannel(Plugin plugin, String channel) {
        if (plugin == null || channel == null) return;
        outgoing.computeIfAbsent(channel, key -> new LinkedHashSet<>()).add(plugin);
    }

    @Override
    public void unregisterIncomingPluginChannel(Plugin plugin, String channel, PluginMessageListener listener) {
        List<PluginMessageListener> listeners = incoming.get(channel);
        if (listeners != null) listeners.remove(listener);
    }

    @Override
    public void unregisterIncomingPluginChannel(Plugin plugin, String channel) {
        incoming.remove(channel);
    }

    @Override
    public void unregisterOutgoingPluginChannel(Plugin plugin, String channel) {
        Set<Plugin> plugins = outgoing.get(channel);
        if (plugins != null) plugins.remove(plugin);
    }

    @Override
    public void unregisterOutgoingPluginChannel(Plugin plugin) {
        outgoing.values().forEach(plugins -> plugins.remove(plugin));
    }

    @Override public boolean isIncomingChannelRegistered(Plugin plugin, String channel) {
        return incoming.containsKey(channel);
    }

    @Override public boolean isOutgoingChannelRegistered(Plugin plugin, String channel) {
        Set<Plugin> plugins = outgoing.get(channel);
        return plugins != null && plugins.contains(plugin);
    }

    @Override public Set<String> getIncomingChannels() {
        return Collections.unmodifiableSet(new LinkedHashSet<>(incoming.keySet()));
    }

    @Override public Set<String> getOutgoingChannels() {
        return Collections.unmodifiableSet(new LinkedHashSet<>(outgoing.keySet()));
    }

    public void dispatchIncoming(Player player, String channel, byte[] data) {
        List<PluginMessageListener> listeners = incoming.get(channel);
        if (listeners == null || listeners.isEmpty()) return;
        for (PluginMessageListener listener : List.copyOf(listeners)) {
            try {
                listener.onPluginMessageReceived(channel, player, data);
                bridge.recordCallback();
            } catch (Throwable ex) {
                bridge.server().getLogger().warning("PluginMessageListener failed on " + channel + ": " + ex);
            }
        }
    }

    /** Emit a STATUS_PUSH(SendPluginMessage) frame to the host. */
    public void sendOutgoing(Plugin plugin, String channel, Player player, byte[] data) {
        Map<String, Object> payload = Json.map();
        payload.put("channel", channel);
        payload.put("plugin", plugin == null ? "" : plugin.getName());
        payload.put("player", player == null ? "" : player.getName());
        payload.put("data", Json.bytesToList(data == null ? new byte[0] : data));
        bridge.push("SendPluginMessage", Json.stringify(payload).getBytes(java.nio.charset.StandardCharsets.UTF_8));
    }
}
