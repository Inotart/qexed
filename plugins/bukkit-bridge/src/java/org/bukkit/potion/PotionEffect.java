package org.bukkit.potion;

/** Minimal PotionEffect value object. */
public class PotionEffect {
    private final PotionEffectType type;
    private final int duration;
    private final int amplifier;

    public PotionEffect(PotionEffectType type, int duration, int amplifier) {
        this.type = type;
        this.duration = duration;
        this.amplifier = amplifier;
    }

    public PotionEffectType getType() { return type; }
    public int getDuration() { return duration; }
    public int getAmplifier() { return amplifier; }
    public boolean isAmbient() { return false; }
    public boolean hasParticles() { return true; }
    public boolean isIcon() { return true; }
}
