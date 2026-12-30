package qexed.bridge;

import java.util.HashSet;
import java.util.Locale;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import org.bukkit.Bukkit;
import org.bukkit.GameMode;
import org.bukkit.Location;
import org.bukkit.World;
import org.bukkit.entity.Player;
import org.bukkit.plugin.Plugin;

/** Bridge-owned Player handle; state comes from host ExternalPlayer payloads. */
public final class BridgePlayer implements Player {
    private final Bridge bridge;
    private UUID uuid;
    private String name;
    private String displayName;
    private int entityId;
    private String dimension;
    private double x;
    private double y;
    private double z;
    private float yaw;
    private float pitch;
    private boolean onGround;
    private GameMode gameMode;
    private double health = 20.0;
    private boolean op;
    private final Set<String> permissions = new HashSet<>();

    public BridgePlayer(Bridge bridge, Map<String, Object> data) {
        this.bridge = bridge;
        update(data);
    }

    public void update(Map<String, Object> data) {
        String rawUuid = Json.asString(data.get("uuid"), "");
        try {
            this.uuid = UUID.fromString(rawUuid);
        } catch (IllegalArgumentException ignored) {
            this.uuid = UUID.nameUUIDFromBytes(rawUuid.isEmpty()
                    ? String.valueOf(data.get("username")).getBytes(java.nio.charset.StandardCharsets.UTF_8)
                    : rawUuid.getBytes(java.nio.charset.StandardCharsets.UTF_8));
        }
        this.name = Json.asString(data.get("username"), "Player");
        this.entityId = Json.asInt(data.get("entity_id"), 0);
        this.dimension = Json.asString(data.get("dimension"), "minecraft:overworld");
        this.x = Json.asDouble(data.get("x"), 0.0);
        this.y = Json.asDouble(data.get("y"), 64.0);
        this.z = Json.asDouble(data.get("z"), 0.0);
        this.yaw = (float) Json.asDouble(data.get("yaw"), 0.0);
        this.pitch = (float) Json.asDouble(data.get("pitch"), 0.0);
        this.onGround = Json.asBool(data.get("on_ground"), true);
        this.gameMode = GameMode.fromId(Json.asInt(data.get("game_mode"), 0));
    }

    public double getX() { return x; }
    public double getY() { return y; }
    public double getZ() { return z; }
    public float getYaw() { return yaw; }
    public float getPitch() { return pitch; }
    public boolean isOnGround() { return onGround; }
    public String getDimension() { return dimension; }
    public World getWorld() { return bridge.server().getWorld(dimension); }

    @Override public int getEntityId() { return entityId; }
    @Override public UUID getUniqueId() { return uuid; }
    @Override public String getName() { return name; }
@Override public boolean isOnline() { return true; }
@Override public boolean hasPlayedBefore() { return true; }
    @Override public String getDisplayName() { return displayName == null ? name : displayName; }
    @Override public void setDisplayName(String displayName) { this.displayName = displayName; }
    @Override public Location getLocation() {
        return new Location(getWorld(), x, y, z, yaw, pitch);
    }
    @Override public boolean isDead() { return health <= 0.0; }
    @Override public double getHealth() { return health; }
    @Override public void setHealth(double health) { this.health = Math.max(0.0, health); }
    @Override public double getMaxHealth() { return 20.0; }
    @Override public GameMode getGameMode() { return gameMode; }
    @Override public boolean isOp() { return op; }
    @Override public void setOp(boolean op) { this.op = op; }
    @Override public boolean hasPermission(String permission) {
        return op || permissions.contains(permission.toLowerCase(Locale.ROOT))
                || bridge.permissionAllows(permission);
    }
    @Override public void setPermission(String permission, boolean value) {
        if (permission == null) return;
        if (value) permissions.add(permission.toLowerCase(Locale.ROOT));
        else permissions.remove(permission.toLowerCase(Locale.ROOT));
    }
    @Override public org.bukkit.Server getServer() { return bridge.server(); }

    @Override public void sendMessage(String message) { bridge.systemMessage(message); }
    @Override public void sendMessage(String[] messages) {
        if (messages != null) for (String message : messages) bridge.systemMessage(message);
    }
    @Override public boolean performCommand(String command) {
        return bridge.executeCommand(command, this, true);
    }
    @Override public void chat(String message) {
        bridge.systemMessage("<" + getName() + "> " + message);
    }
    @Override public void sendPluginMessage(Plugin source, String channel, byte[] message) {
        bridge.messenger().sendOutgoing(source, channel, this, message);
    }
    @Override public void sendTitle(String title, String subtitle) {
        Map<String, Object> payload = Json.map();
        payload.put("title", title == null ? "" : title);
        payload.put("subtitle", subtitle == null ? "" : subtitle);
        bridge.action("SetTitle", payload);
    }
    @Override public void sendActionBar(String message) {
        bridge.action("SetTitle", message == null ? "" : message);
    }
    @Override public void teleport(Location location) {
        if (location == null) return;
        Map<String, Object> payload = Json.map();
        payload.put("dimension", location.getWorld() == null ? dimension : location.getWorld().getName());
        payload.put("x", location.getX());
        payload.put("y", location.getY());
        payload.put("z", location.getZ());
        payload.put("yaw", location.getYaw());
        payload.put("pitch", location.getPitch());
        bridge.action("Teleport", payload);
    }

    @Override public Spigot spigot() {
        return new Spigot() {
            @Override public String getLocale() { return "zh-CN"; }
            @Override public void sendMessage(String message) { BridgePlayer.this.sendMessage(message); }
        };
    }
}
