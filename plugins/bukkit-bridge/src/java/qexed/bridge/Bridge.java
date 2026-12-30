package qexed.bridge;

import java.io.IOException;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import org.bukkit.Location;
import org.bukkit.Material;
import org.bukkit.block.Block;
import org.bukkit.command.CommandSender;
import org.bukkit.configuration.file.YamlConfiguration;
import org.bukkit.entity.Player;
import org.bukkit.event.block.BlockBreakEvent;
import org.bukkit.event.block.BlockPlaceEvent;
import org.bukkit.event.entity.EntityDamageByEntityEvent;
import org.bukkit.event.entity.EntityDamageEvent;
import org.bukkit.event.entity.EntityDeathEvent;
import org.bukkit.event.inventory.InventoryClickEvent;
import org.bukkit.event.player.AsyncPlayerChatEvent;
import org.bukkit.event.player.PlayerCommandPreprocessEvent;
import org.bukkit.event.player.PlayerDeathEvent;
import org.bukkit.event.player.PlayerInteractEvent;
import org.bukkit.event.player.PlayerJoinEvent;
import org.bukkit.event.player.PlayerMoveEvent;
import org.bukkit.event.player.PlayerQuitEvent;
import org.bukkit.plugin.Plugin;
import org.bukkit.plugin.ServicesManager;
import org.bukkit.plugin.java.JavaPlugin;

/** Central bridge state: plugins, commands, event bus, scheduler, messenger, action batch. */
public final class Bridge {
    /** Sink for STATUS_PUSH frames emitted by plugins (e.g. SendPluginMessage). */
    public interface PushSink {
        void send(String event, byte[] payload) throws IOException;
    }

    private final Path pluginsDir;
    private final BridgeServer server;
    private final BridgeEventBus eventBus;
    private final ServicesManager services = new BridgeServicesManager();
    private final BridgeScheduler scheduler;
    private final BridgeGlobalRegionScheduler globalRegionScheduler = new BridgeGlobalRegionScheduler(this);
    private final BridgeAsyncScheduler asyncScheduler = new BridgeAsyncScheduler(this);
    private final BridgeMessenger messenger;
    private final BridgeConsoleSender consoleSender;
    private final PluginLoader loader;

    private final Map<String, JavaPlugin> plugins = new LinkedHashMap<>();
    private final List<String> failedPlugins = new ArrayList<>();
    private final Map<String, BridgeCommand> commands = new LinkedHashMap<>();
    private final Map<String, String> permissionDefaults = new LinkedHashMap<>();
    private final Map<String, BridgePlayer> players = new LinkedHashMap<>();
    private final List<Map<String, Object>> actions = new ArrayList<>();

    private PushSink pushSink;
    private long dispatchCalls;
    private long eventsDispatched;
    private long callbacks;
    private long actionsProduced;
    private long commandCalls;
    private long notifications;
    private long pushCount;

    public Bridge(Path pluginsDir) {
        this.pluginsDir = pluginsDir;
        this.server = new BridgeServer(this);
        this.eventBus = new BridgeEventBus(this);
        this.scheduler = new BridgeScheduler(this);
        this.messenger = new BridgeMessenger(this);
        this.consoleSender = new BridgeConsoleSender(this);
        this.loader = new PluginLoader(this);
        org.bukkit.Bukkit.setServer(server);
    }

    public void setPushSink(PushSink pushSink) { this.pushSink = pushSink; }

    public Path getPluginsDir() { return pluginsDir; }
    public BridgeServer server() { return server; }
    public BridgeEventBus eventBus() { return eventBus; }
    public ServicesManager services() { return services; }
    public BridgeScheduler scheduler() { return scheduler; }
    public BridgeGlobalRegionScheduler globalRegionScheduler() { return globalRegionScheduler; }
    public BridgeAsyncScheduler asyncScheduler() { return asyncScheduler; }
    public BridgeMessenger messenger() { return messenger; }
    public BridgeConsoleSender consoleSender() { return consoleSender; }

    public void loadPlugins() { loader.loadAll(); }
    public void shutdown() { loader.disableAll(); scheduler.cancelAllTasks(); }

    public void recordCallback() { callbacks++; }

    public Map<String, JavaPlugin> getPlugins() { return Collections.unmodifiableMap(plugins); }
    public List<PluginClassLoader> classLoaders() { return Collections.unmodifiableList(loader.classLoaders()); }
    public Map<String, BridgePlayer> getPlayers() { return Collections.unmodifiableMap(players); }
    public JavaPlugin getPlugin(String name) { return plugins.get(name); }
    public List<String> getFailedPlugins() { return Collections.unmodifiableList(failedPlugins); }
    public void addFailedPlugin(String reason) { failedPlugins.add(reason); }
    public Map<String, BridgeCommand> getCommands() { return Collections.unmodifiableMap(commands); }

    public void unregisterCommandsOf(Plugin plugin) {
        commands.values().removeIf(command -> command.getPlugin() == plugin);
    }

    public void registerPlugin(JavaPlugin plugin) { plugins.put(plugin.getName(), plugin); }

    /** Register `plugin.yml` permission defaults (`true`/`false`/`op`/`not op`). */
    public void registerPermissions(org.bukkit.plugin.PluginDescriptionFile description) {
        for (Map.Entry<String, Object> entry : description.getPermissions().entrySet()) {
            String defaultRule = "false";
            if (entry.getValue() instanceof Map<?, ?> meta) {
                defaultRule = Json.asString(meta.get("default"), "false");
            } else if (entry.getValue() instanceof String text) {
                defaultRule = text;
            }
            permissionDefaults.put(entry.getKey().toLowerCase(java.util.Locale.ROOT), defaultRule);
        }
    }

    /** Resolve a permission against plugin.yml defaults (Bukkit `default: true|false|op|not op`). */
    public boolean permissionAllows(String permission) {
        String rule = permissionDefaults.get(permission.toLowerCase(java.util.Locale.ROOT));
        return rule != null && rule.equalsIgnoreCase("true");
    }
    public void registerCommand(BridgeCommand command) {
        commands.put(command.getName().toLowerCase(java.util.Locale.ROOT), command);
        for (String alias : command.getAliases()) {
            commands.put(alias.toLowerCase(java.util.Locale.ROOT), command);
        }
    }

    /** Record an ExternalAction in serde external-tag JSON form: `{"Variant": payload}`. */
    public void action(String variant, Object payload) {
        Map<String, Object> entry = Json.map();
        entry.put(variant, payload);
        synchronized (actions) {
            actions.add(entry);
            actionsProduced++;
        }
    }

    public void systemMessage(String message) {
        if (message != null && !message.isEmpty()) action("SystemMessage", message);
    }

    public void push(String event, byte[] payload) {
        pushCount++;
        if (pushSink != null) {
            try {
                pushSink.send(event, payload);
            } catch (IOException ex) {
                server.getLogger().warning("push " + event + " failed: " + ex);
            }
        }
    }

    /** Handle op `Call` / `dispatch`: EventBatch JSON -> ActionBatch JSON. */
    public byte[] dispatch(byte[] eventBatchJson) {
        dispatchCalls++;
        Object parsed = Json.parse(new String(eventBatchJson, java.nio.charset.StandardCharsets.UTF_8));
        List<Object> events = Json.asList(Json.asMap(parsed).get("events"));
        for (Object item : events) {
            Map<String, Object> event = Json.asMap(item);
            if (event.isEmpty()) continue;
            String variant = event.keySet().iterator().next();
            dispatchEvent(variant, Json.asMap(event.get(variant)));
        }
        scheduler.tick();
        return takeActionBatch();
    }

    private byte[] takeActionBatch() {
        Map<String, Object> batch = Json.map();
        synchronized (actions) {
            batch.put("actions", new ArrayList<>(actions));
            actions.clear();
        }
        return Json.stringify(batch).getBytes(java.nio.charset.StandardCharsets.UTF_8);
    }

    /** Map a host ExternalEvent variant to a Java event; zero listeners => zero callbacks. */
    private void dispatchEvent(String variant, Map<String, Object> fields) {
        eventsDispatched++;
        switch (variant) {
            case "PlayerJoin" -> {
                if (!eventBus.hasListeners(PlayerJoinEvent.class)) return;
                BridgePlayer player = playerFrom(fields.get("player"));
                PlayerJoinEvent event = new PlayerJoinEvent(player, player.getName() + " joined the game");
                eventBus.callEvent(event);
                if (event.getJoinMessage() != null) systemMessage(event.getJoinMessage());
            }
            case "PlayerLeave" -> {
                if (!eventBus.hasListeners(PlayerQuitEvent.class)) return;
                BridgePlayer player = playerFrom(fields.get("player"));
                PlayerQuitEvent event = new PlayerQuitEvent(player, player.getName() + " left the game");
                eventBus.callEvent(event);
                if (event.getQuitMessage() != null) systemMessage(event.getQuitMessage());
                players.remove(player.getUniqueId().toString());
            }
            case "Chat" -> {
                if (!eventBus.hasListeners(AsyncPlayerChatEvent.class)) return;
                BridgePlayer player = playerFrom(fields.get("player"));
                AsyncPlayerChatEvent event = new AsyncPlayerChatEvent(player, Json.asString(fields.get("message"), ""));
                eventBus.callEvent(event);
                if (!event.isCancelled()) {
                    systemMessage("<" + player.getName() + "> " + event.getMessage());
                }
            }
            case "Command" -> {
                BridgePlayer player = playerFrom(fields.get("player"));
                String line = Json.asString(fields.get("command"), "");
                if (eventBus.hasListeners(PlayerCommandPreprocessEvent.class)) {
                    PlayerCommandPreprocessEvent event = new PlayerCommandPreprocessEvent(player, line);
                    eventBus.callEvent(event);
                    if (event.isCancelled()) return;
                    line = event.getMessage();
                }
                // Commands declared in plugin.yml are dispatched even without a preprocess listener.
                executeCommand(line, player, false);
            }
            case "BlockBreak" -> {
                if (!eventBus.hasListeners(BlockBreakEvent.class)) return;
                BridgePlayer player = playerFrom(fields.get("player"));
                Block block = blockFrom(fields, player);
                eventBus.callEvent(new BlockBreakEvent(player, block));
            }
            case "BlockPlace" -> {
                if (!eventBus.hasListeners(BlockPlaceEvent.class)) return;
                BridgePlayer player = playerFrom(fields.get("player"));
                Block block = blockFrom(fields, player);
                eventBus.callEvent(new BlockPlaceEvent(player, block, null));
            }
            case "PlayerAttack" -> {
                boolean hasByEntity = eventBus.hasListeners(EntityDamageByEntityEvent.class);
                boolean hasDamage = eventBus.hasListeners(EntityDamageEvent.class);
                if (!hasByEntity && !hasDamage) return;
                BridgePlayer attacker = playerFrom(fields.get("player"));
                EntityDamageEvent.DamageCause cause = EntityDamageEvent.DamageCause.ENTITY_ATTACK;
                EntityDamageByEntityEvent event = new EntityDamageByEntityEvent(
                        attacker, targetEntity(fields, attacker), cause,
                        Json.asDouble(fields.get("damage"), 1.0));
                eventBus.callEvent(event);
                Map<String, Object> payload = Json.map();
                payload.put("entity_id", Json.asInt(fields.get("target_entity_id"), 0));
                payload.put("cancel", event.isCancelled());
                if (event.getDamage() != Json.asDouble(fields.get("damage"), 1.0)) {
                    payload.put("damage", event.getDamage());
                }
                action("EntityAttackResult", payload);
            }
            case "PlayerDeath" -> {
                boolean hasDeath = eventBus.hasListeners(PlayerDeathEvent.class);
                boolean hasEntityDeath = eventBus.hasListeners(EntityDeathEvent.class);
                if (!hasDeath && !hasEntityDeath) return;
                BridgePlayer player = playerFrom(fields.get("player"));
                String cause = Json.asString(fields.get("cause"), "unknown");
                if (hasDeath) {
                    PlayerDeathEvent event = new PlayerDeathEvent(
                            player, cause, player.getName() + " died (" + cause + ")");
                    eventBus.callEvent(event);
                    if (event.getDeathMessage() != null) systemMessage(event.getDeathMessage());
                }
                if (hasEntityDeath) eventBus.callEvent(new EntityDeathEvent(player, cause));
            }
            case "ContainerClick" -> {
                if (!eventBus.hasListeners(InventoryClickEvent.class)) return;
                BridgePlayer player = playerFrom(fields.get("player"));
                eventBus.callEvent(new InventoryClickEvent(
                        player, Json.asInt(fields.get("slot"), 0), Json.asInt(fields.get("button"), 0)));
            }
            case "UseItemOn" -> {
                if (!eventBus.hasListeners(PlayerInteractEvent.class)) return;
                BridgePlayer player = playerFrom(fields.get("player"));
                Block block = blockFrom(fields, player);
                eventBus.callEvent(new PlayerInteractEvent(
                        player, PlayerInteractEvent.Action.RIGHT_CLICK_BLOCK, block));
            }
            case "PlayerMove" -> {
                if (!eventBus.hasListeners(PlayerMoveEvent.class)) return;
                BridgePlayer player = playerFrom(fields.get("player"));
                Location from = player.getLocation();
                Location to = new Location(from.getWorld(), player.getX(), player.getY(), player.getZ(),
                        player.getYaw(), player.getPitch());
                eventBus.callEvent(new PlayerMoveEvent(player, from, to));
            }
            default -> { /* Other host events (tick/move/query) have no MVP listener mapping. */ }
        }
    }

    private Block blockFrom(Map<String, Object> fields, BridgePlayer player) {
        Material material = Material.matchMaterial(Json.asString(fields.get("block_name"), ""));
        return new Block(player.getWorld(), Json.asInt(fields.get("x"), 0),
                Json.asInt(fields.get("y"), 0), Json.asInt(fields.get("z"), 0), material);
    }

    private org.bukkit.entity.Entity targetEntity(Map<String, Object> fields, BridgePlayer attacker) {
        Map<String, Object> targetPlayer = Json.asMap(fields.get("target_player"));
        if (!targetPlayer.isEmpty()) return playerFrom(targetPlayer);
        return attacker;
    }

    /** Get or create a bridge player from a host ExternalPlayer JSON object. */
    public BridgePlayer playerFrom(Object raw) {
        Map<String, Object> data = Json.asMap(raw);
        String uuid = Json.asString(data.get("uuid"), "");
        if (uuid.isEmpty()) uuid = Json.asString(data.get("username"), "unknown");
        BridgePlayer existing = players.get(uuid);
        if (existing != null) {
            existing.update(data);
            return existing;
        }
        BridgePlayer created = new BridgePlayer(this, data);
        players.put(uuid, created);
        return created;
    }

    /** Handle op `Notify`. */
    public void notify(String event, byte[] payload) {
        notifications++;
        switch (event) {
            case "PluginMessage" -> {
                Map<String, Object> data = Json.asMap(Json.parse(new String(payload, java.nio.charset.StandardCharsets.UTF_8)));
                BridgePlayer player = playerFrom(data.get("player"));
                messenger.dispatchIncoming(player, Json.asString(data.get("channel"), ""),
                        Json.asBytes(data.get("data")));
            }
            case "tick" -> scheduler.tick();
            case "emit_push" -> push("NotifyPush", payload);
            default -> { /* Unknown notifications are ignored without failing the batch. */ }
        }
    }

    /** Handle op `Call` methods. */
    public byte[] callMethod(String method, byte[] payload) {
        return switch (method) {
            case "dispatch" -> dispatch(payload);
            case "plugins" -> pluginsJson().getBytes(java.nio.charset.StandardCharsets.UTF_8);
            case "commands" -> executeCommandJson(payload).getBytes(java.nio.charset.StandardCharsets.UTF_8);
            case "stats" -> statsJson().getBytes(java.nio.charset.StandardCharsets.UTF_8);
            case "subscriptions" -> Json.stringify(new ArrayList<>(eventBus.getEventSubscriptions()))
                    .getBytes(java.nio.charset.StandardCharsets.UTF_8);
            case "push" -> {
                Map<String, Object> data = Json.asMap(Json.parse(new String(payload, java.nio.charset.StandardCharsets.UTF_8)));
                push(Json.asString(data.get("event"), "BridgePush"),
                        Json.stringify(data.getOrDefault("payload", ""))
                                .getBytes(java.nio.charset.StandardCharsets.UTF_8));
                yield "{\"ok\":true}".getBytes(java.nio.charset.StandardCharsets.UTF_8);
            }
            case "kill" -> {
                System.err.println("[qexed.bridge] simulated crash requested");
                System.err.flush();
                System.exit(7);
                yield new byte[0];
            }
            default -> throw new IllegalArgumentException("unknown method: " + method);
        };
    }

    private String pluginsJson() {
        Map<String, Object> out = Json.map();
        List<Object> loaded = new ArrayList<>();
        for (JavaPlugin plugin : plugins.values()) {
            Map<String, Object> entry = Json.map();
            entry.put("name", plugin.getName());
            entry.put("version", plugin.getDescription().getVersion());
            loaded.add(entry);
        }
        out.put("loaded", loaded);
        out.put("failed", new ArrayList<>(failedPlugins));
        List<Object> commandNames = new ArrayList<>(commands.keySet());
        out.put("commands", commandNames);
        out.put("subscriptions", new ArrayList<>(eventBus.getEventSubscriptions()));
        return Json.stringify(out);
    }

    private String statsJson() {
        Map<String, Object> out = Json.map();
        out.put("dispatch_calls", dispatchCalls);
        out.put("events_dispatched", eventsDispatched);
        out.put("callbacks", callbacks);
        out.put("actions_produced", actionsProduced);
        out.put("command_calls", commandCalls);
        out.put("notifications", notifications);
        out.put("push_count", pushCount);
        out.put("plugins_loaded", plugins.size());
        out.put("plugins_failed", failedPlugins.size());
        out.put("subscriptions", new ArrayList<>(eventBus.getEventSubscriptions()));
        return Json.stringify(out);
    }

    private String executeCommandJson(byte[] payload) {
        Map<String, Object> data = Json.asMap(Json.parse(new String(payload, java.nio.charset.StandardCharsets.UTF_8)));
        String line = Json.asString(data.get("command"), "");
        BridgePlayer player = data.containsKey("player") ? playerFrom(data.get("player")) : null;
        boolean handled = executeCommand(line, player, false);
        Map<String, Object> out = Json.map();
        out.put("handled", handled);
        synchronized (actions) {
            out.put("actions", new ArrayList<>(actions));
            actions.clear();
        }
        return Json.stringify(out);
    }

    /** Dispatch a Bukkit command from a player or the console. */
    public boolean executeCommand(String line, CommandSender sender, boolean preprocess) {
        if (line == null || line.isBlank()) return false;
        String commandLine = line.trim();
        if (commandLine.startsWith("/")) commandLine = commandLine.substring(1).trim();
        commandCalls++;
        if (preprocess && sender instanceof BridgePlayer player) {
            PlayerCommandPreprocessEvent event = new PlayerCommandPreprocessEvent(player, "/" + commandLine);
            eventBus.callEvent(event);
            if (event.isCancelled()) return false;
            commandLine = event.getMessage().replaceFirst("^/", "").trim();
        }
        String[] parts = commandLine.split("\\s+");
        String name = parts[0].toLowerCase(java.util.Locale.ROOT);
        BridgeCommand command = commands.get(name);
        if (command == null) return false;
        String[] args = parts.length > 1 ? java.util.Arrays.copyOfRange(parts, 1, parts.length) : new String[0];
        if (!command.getPermission().isEmpty() && sender != null
                && !sender.hasPermission(command.getPermission())) {
            systemMessage("You do not have permission to do that.");
            return true;
        }
        boolean result = command.execute(sender == null ? consoleSender : sender, name, args);
        if (!result) systemMessage(command.getUsage());
        return true;
    }

    public Set<String> subscriptionNames() { return eventBus.getEventSubscriptions(); }
}
