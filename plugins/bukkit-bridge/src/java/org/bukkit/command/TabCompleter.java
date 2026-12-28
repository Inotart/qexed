package org.bukkit.command;

import java.util.List;

/** Optional command tab completion callback. */
public interface TabCompleter {
    List<String> onTabComplete(CommandSender sender, Command command, String alias, String[] args);
}
