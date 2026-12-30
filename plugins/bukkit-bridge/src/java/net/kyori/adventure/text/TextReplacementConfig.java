package net.kyori.adventure.text;

/** Minimal Adventure TextReplacementConfig subset. */
public final class TextReplacementConfig {
    private final String match;
    private final Component replacement;

    private TextReplacementConfig(String match, Component replacement) {
        this.match = match;
        this.replacement = replacement;
    }

    public static Builder builder() { return new Builder(); }
    public String match() { return match; }
    public Component replacement() { return replacement; }

    public static final class Builder {
        private String match;
        private Component replacement;

        public Builder match(String match) { this.match = match; return this; }
        public Builder replacement(Component replacement) { this.replacement = replacement; return this; }
        public TextReplacementConfig build() { return new TextReplacementConfig(match, replacement); }
    }
}
