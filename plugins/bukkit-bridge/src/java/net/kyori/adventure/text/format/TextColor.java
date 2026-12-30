package net.kyori.adventure.text.format;

import java.util.Locale;

/** Minimal Adventure TextColor contract. */
public interface TextColor {
    static TextColor fromRGB(int rgb) { return new Impl(rgb); }
    static TextColor fromHexString(String hex) {
        return new Impl(Integer.parseInt(hex.replace("#", ""), 16));
    }
    static TextColor color(String hex) { return fromHexString(hex); }
    static TextColor color(int rgb) { return fromRGB(rgb); }
    static TextColor named(String name) { return new Impl(0xffffff); }

    int value();
    default String asHexString() { return String.format(Locale.ROOT, "#%06x", value()); }

    final class Impl implements TextColor {
        private final int rgb;
        Impl(int rgb) { this.rgb = rgb; }
        @Override public int value() { return rgb; }
        @Override public String toString() { return asHexString(); }
    }
}
