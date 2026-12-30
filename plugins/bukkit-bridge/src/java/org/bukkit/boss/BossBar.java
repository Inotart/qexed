package org.bukkit.boss;

import java.util.Collection;
import java.util.Collections;
import net.kyori.adventure.text.Component;
import org.bukkit.entity.Player;

/** Minimal BossBar contract (Bukkit signature compatible). */
public interface BossBar {
    static BossBar createBossBar(String title, BarColor color, BarStyle style) { return Impl.INSTANCE; }
    static BossBar createBossBar(Component title, BarColor color, BarStyle style) { return Impl.INSTANCE; }

    String getTitle();
    void setTitle(String title);
    void setTitle(Component title);
    double getProgress();
    void setProgress(double progress);
    boolean isVisible();
    void setVisible(boolean visible);
    void addPlayer(Player player);
    void removePlayer(Player player);
    void removeAll();
    Collection<Player> getPlayers();
    BarColor getColor();
    void setColor(BarColor color);
    BarStyle getStyle();
    void setStyle(BarStyle style);
    boolean addFlag(Flag flag);
    boolean removeFlag(Flag flag);
    boolean hasFlag(Flag flag);
    void show();
    void hide();

    enum BarColor { PINK, BLUE, RED, GREEN, YELLOW, PURPLE, WHITE }
    enum BarStyle { SOLID, SEGMENTED_6, SEGMENTED_10, SEGMENTED_12, SEGMENTED_20 }
    enum Flag { DARKEN_SCREEN, PLAY_BOSS_MUSIC, CREATE_WORLD_FOG }

    final class Impl implements BossBar {
        static final Impl INSTANCE = new Impl();
        @Override public String getTitle() { return ""; }
        @Override public void setTitle(String title) {}
        @Override public void setTitle(Component title) {}
        @Override public double getProgress() { return 0.0; }
        @Override public void setProgress(double progress) {}
        @Override public boolean isVisible() { return false; }
        @Override public void setVisible(boolean visible) {}
        @Override public void addPlayer(Player player) {}
        @Override public void removePlayer(Player player) {}
        @Override public void removeAll() {}
        @Override public Collection<Player> getPlayers() { return Collections.emptyList(); }
        @Override public BarColor getColor() { return BarColor.PURPLE; }
        @Override public void setColor(BarColor color) {}
        @Override public BarStyle getStyle() { return BarStyle.SOLID; }
        @Override public void setStyle(BarStyle style) {}
        @Override public boolean addFlag(Flag flag) { return false; }
        @Override public boolean removeFlag(Flag flag) { return false; }
        @Override public boolean hasFlag(Flag flag) { return false; }
        @Override public void show() {}
        @Override public void hide() {}
    }
}
