package me.lucko.luckperms.lib.adventure.key;

/** LuckPerms shaded Adventure Key stub. */
public interface Key {
    String namespace();
    String value();
    static Key key(String namespace, String value) {
        final String ns = namespace;
        final String v = value;
        return new Key() {
            @Override public String namespace() { return ns; }
            @Override public String value() { return v; }
            @Override public String toString() { return ns + ":" + v; }
        };
    }
}
