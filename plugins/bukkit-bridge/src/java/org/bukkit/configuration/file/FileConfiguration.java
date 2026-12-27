package org.bukkit.configuration.file;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import org.bukkit.configuration.MemorySection;
import qexed.bridge.Yaml;

/** File-backed configuration with YAML subset load/save. */
public class FileConfiguration extends MemorySection {

    public void loadFromString(String contents) {
        values.clear();
        if (contents != null && !contents.isBlank()) {
            values.putAll(Yaml.parse(contents));
        }
    }

    public void loadFrom(File file) throws IOException {
        values.clear();
        if (file.isFile()) {
            loadFromString(Files.readString(file.toPath(), StandardCharsets.UTF_8));
        }
    }

    public String saveToString() {
        return Yaml.dump(values);
    }

    public void save(File file) throws IOException {
        File parent = file.getParentFile();
        if (parent != null) Files.createDirectories(parent.toPath());
        Files.writeString(file.toPath(), saveToString(), StandardCharsets.UTF_8);
    }

    public void save(java.nio.file.Path path) throws IOException {
        save(path.toFile());
    }

    public static FileConfiguration loadFromFile(File file) throws IOException {
        FileConfiguration config = new FileConfiguration();
        if (file.isFile()) {
            config.loadFromString(Files.readString(file.toPath(), StandardCharsets.UTF_8));
        }
        return config;
    }
}
