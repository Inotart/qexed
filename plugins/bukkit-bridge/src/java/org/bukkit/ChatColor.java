package org.bukkit;

/** Minimal legacy color codes. */
public enum ChatColor {
    BLACK('0'), DARK_BLUE('1'), DARK_GREEN('2'), DARK_AQUA('3'),
    DARK_RED('4'), DARK_PURPLE('5'), GOLD('6'), GRAY('7'),
    DARK_GRAY('8'), BLUE('9'), GREEN('a'), AQUA('b'),
    RED('c'), LIGHT_PURPLE('d'), YELLOW('e'), WHITE('f'),
    BOLD('l'), ITALIC('o'), UNDERLINE('n'), STRIKETHROUGH('m'), RESET('r');

    private final char code;

    ChatColor(char code) { this.code = code; }

    public String toString() { return "§" + code; }

    public static String stripColor(String input) {
        if (input == null) return null;
        return input.replaceAll("§[0-9a-fk-or]", "");
    }

    public static String translateAlternateColorCodes(char altColorChar, String inputText) {
        if (inputText == null) return null;
        return inputText.replace(altColorChar, '§');
    }
}
