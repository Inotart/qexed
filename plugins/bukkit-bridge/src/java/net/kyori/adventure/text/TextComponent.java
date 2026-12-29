package net.kyori.adventure.text;

/** Mutable Adventure text component builder subset. */
public final class TextComponent implements Component {
    private String content;

    public TextComponent() { this.content = ""; }

    public TextComponent(String content) { this.content = content == null ? "" : content; }

    @Override public String content() { return content; }

    public TextComponent content(String next) {
        this.content = next == null ? "" : next;
        return this;
    }

    @Override public String toString() { return content; }
}
