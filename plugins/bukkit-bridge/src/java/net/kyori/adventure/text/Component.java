package net.kyori.adventure.text;

/** Minimal Adventure Component stub for third-party Bukkit/Paper jars in the isolated JVM bridge. */
public interface Component {
    static Component empty() { return text(""); }

    static TextComponent text(String content) { return new TextComponent(content); }

    static TextComponent text() { return new TextComponent(""); }

    String content();
}
