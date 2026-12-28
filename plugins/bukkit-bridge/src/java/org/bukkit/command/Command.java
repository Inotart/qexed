package org.bukkit.command;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;

/** Minimal Bukkit Command with description/usage/aliases/permission metadata. */
public class Command {
    private final String name;
    private String description = "";
    private String usage = "";
    private String permission = "";
    private final List<String> aliases = new ArrayList<>();
    private CommandExecutor executor;
    private TabCompleter tabCompleter;

    public Command(String name) { this.name = name; }

    public String getName() { return name; }
    public String getDescription() { return description; }
    public void setDescription(String description) { this.description = description == null ? "" : description; }
    public String getUsage() { return usage.isEmpty() ? "/" + name : usage; }
    public void setUsage(String usage) { this.usage = usage == null ? "" : usage; }
    public String getPermission() { return permission; }
    public void setPermission(String permission) { this.permission = permission == null ? "" : permission; }
    public List<String> getAliases() { return Collections.unmodifiableList(aliases); }
    public void setAliases(List<String> aliases) {
        this.aliases.clear();
        if (aliases != null) this.aliases.addAll(aliases);
    }
    public CommandExecutor getExecutor() { return executor; }
    public void setExecutor(CommandExecutor executor) { this.executor = executor; }
    public TabCompleter getTabCompleter() { return tabCompleter; }
    public void setTabCompleter(TabCompleter tabCompleter) { this.tabCompleter = tabCompleter; }

    public boolean execute(CommandSender sender, String commandLabel, String[] args) {
        if (executor != null) return executor.onCommand(sender, this, commandLabel, args);
        return false;
    }

    public List<String> tabComplete(CommandSender sender, String alias, String[] args) {
        if (tabCompleter != null) return tabCompleter.onTabComplete(sender, this, alias, args);
        return Collections.emptyList();
    }
}
