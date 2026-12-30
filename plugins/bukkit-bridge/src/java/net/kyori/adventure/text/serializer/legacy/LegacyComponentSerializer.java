package net.kyori.adventure.text.serializer.legacy;

import net.kyori.adventure.text.Component;

/** Minimal Adventure legacy serializer (interface descriptor compatible). */
public interface LegacyComponentSerializer {
    static LegacyComponentSerializer legacy() { return Impl.INSTANCE; }
    static LegacyComponentSerializer legacyAmpersand() { return Impl.INSTANCE; }

    Component deserialize(String input);
    String serialize(Component component);
    char character();
    boolean useUnusualReplacementSequences();

    final class Impl implements LegacyComponentSerializer {
        static final Impl INSTANCE = new Impl();
        @Override public Component deserialize(String input) { return null; }
        @Override public String serialize(Component component) { return ""; }
        @Override public char character() { return '&'; }
        @Override public boolean useUnusualReplacementSequences() { return false; }
    }
}
