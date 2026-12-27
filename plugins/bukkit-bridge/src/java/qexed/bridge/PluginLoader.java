package qexed.bridge;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.lang.reflect.InvocationTargetException;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.jar.JarEntry;
import java.util.jar.JarFile;
import java.util.logging.Level;
import java.util.logging.Logger;
import org.bukkit.plugin.PluginDescriptionFile;
import org.bukkit.plugin.java.JavaPlugin;

/** Discovers plugin.yml jars/dirs, resolves depend/softdepend/loadbefore, enables in topology order. */
public final class PluginLoader {
    private record Candidate(Path path, ClassLoaderSource source, PluginDescriptionFile description) {}

    private enum ClassLoaderSource { JAR, DIRECTORY }

    private final Bridge bridge;
    private final Logger logger = Logger.getLogger("qexed.bridge.loader");
    private final List<JavaPlugin> loadedOrder = new ArrayList<>();
    private final List<PluginClassLoader> classLoaders = new ArrayList<>();

    public PluginLoader(Bridge bridge) { this.bridge = bridge; }

    public void loadAll() {
        Map<String, Candidate> discovered = discover();
        List<Candidate> ordered = topologicalSort(discovered);
        for (Candidate candidate : ordered) {
            enable(candidate);
        }
    }

    private Map<String, Candidate> discover() {
        Map<String, Candidate> result = new LinkedHashMap<>();
        Path dir = bridge.getPluginsDir();
        if (!Files.isDirectory(dir)) {
            logger.warning("plugins directory does not exist: " + dir);
            return result;
        }
        List<Path> candidates;
        try (var stream = Files.list(dir)) {
            candidates = stream.sorted(Comparator.comparing(Path::getFileName)).toList();
        } catch (IOException ex) {
            logger.log(Level.WARNING, "cannot list plugins directory: " + dir, ex);
            return result;
        }
        for (Path path : candidates) {
            try {
                Map<String, Object> raw = null;
                ClassLoaderSource source = null;
                if (Files.isRegularFile(path) && path.toString().endsWith(".jar")) {
                    raw = readFromJar(path);
                    source = ClassLoaderSource.JAR;
                } else if (Files.isDirectory(path) && Files.isRegularFile(path.resolve("plugin.yml"))) {
                    raw = Yaml.parse(Files.readString(path.resolve("plugin.yml"), StandardCharsets.UTF_8));
                    source = ClassLoaderSource.DIRECTORY;
                }
                if (raw == null) continue;
                PluginDescriptionFile description = new PluginDescriptionFile(raw);
                if (description.getName().isBlank() || description.getMain().isBlank()) {
                    bridge.addFailedPlugin(path.getFileName() + ": plugin.yml missing name or main");
                    logger.warning("plugin.yml missing name or main: " + path);
                    continue;
                }
                result.put(description.getName(), new Candidate(path, source, description));
            } catch (Exception ex) {
                bridge.addFailedPlugin(path.getFileName() + ": " + ex.getMessage());
                logger.log(Level.WARNING, "failed to read plugin descriptor " + path, ex);
            }
        }
        return result;
    }

    private static Map<String, Object> readFromJar(Path jar) throws IOException {
        try (JarFile file = new JarFile(jar.toFile())) {
            JarEntry entry = file.getJarEntry("plugin.yml");
            if (entry == null) return null;
            try (InputStream in = file.getInputStream(entry)) {
                return Yaml.parse(new String(in.readAllBytes(), StandardCharsets.UTF_8));
            }
        }
    }

    /** DFS topological order: dependencies first; hard-missing deps and cycles are reported as failures. */
    private List<Candidate> topologicalSort(Map<String, Candidate> discovered) {
        Map<String, Candidate> active = new LinkedHashMap<>(discovered);
        Set<String> hardFailed = new LinkedHashSet<>();
        for (Candidate candidate : active.values()) {
            for (String dep : candidate.description().getDepend()) {
                if (!active.containsKey(dep)) {
                    hardFailed.add(candidate.description().getName());
                    String reason = candidate.description().getName() + ": missing depend " + dep;
                    bridge.addFailedPlugin(reason);
                    logger.warning(reason);
                }
            }
        }
        for (String name : hardFailed) active.remove(name);

        // edges[name] = plugins that must be enabled before `name`.
        Map<String, Set<String>> edges = new HashMap<>();
        for (String name : active.keySet()) edges.put(name, new LinkedHashSet<>());
        for (Candidate candidate : active.values()) {
            String name = candidate.description().getName();
            for (String dep : candidate.description().getDepend()) {
                if (active.containsKey(dep)) edges.get(name).add(dep);
            }
            for (String soft : candidate.description().getSoftDepend()) {
                if (active.containsKey(soft)) edges.get(name).add(soft);
            }
            for (String before : candidate.description().getLoadBefore()) {
                // `loadbefore: [B]` means this plugin must be enabled before B.
                if (active.containsKey(before)) edges.get(before).add(name);
            }
        }

        List<Candidate> order = new ArrayList<>();
        Set<String> visiting = new LinkedHashSet<>();
        Set<String> visited = new LinkedHashSet<>();
        for (String name : active.keySet()) {
            visit(name, active, edges, visiting, visited, order);
        }
        return order;
    }

    private void visit(String name, Map<String, Candidate> active, Map<String, Set<String>> edges,
                       Set<String> visiting, Set<String> visited, List<Candidate> order) {
        Candidate candidate = active.get(name);
        if (candidate == null || visited.contains(name)) return;
        if (visiting.contains(name)) {
            String reason = name + ": dependency cycle";
            bridge.addFailedPlugin(reason);
            logger.warning(reason);
            return;
        }
        visiting.add(name);
        for (String prerequisite : edges.getOrDefault(name, Set.of())) {
            visit(prerequisite, active, edges, visiting, visited, order);
        }
        visiting.remove(name);
        visited.add(name);
        order.add(candidate);
    }

    private void enable(Candidate candidate) {
        PluginDescriptionFile description = candidate.description();
        String name = description.getName();
        try {
            URL[] urls = candidate.source() == ClassLoaderSource.JAR
                    ? new URL[]{candidate.path().toUri().toURL()}
                    : new URL[]{candidate.path().resolve("classes").toUri().toURL(),
                            candidate.path().toUri().toURL()};
            PluginClassLoader classLoader = new PluginClassLoader(name, urls, Main.class.getClassLoader());
            Class<?> mainClass = Class.forName(description.getMain(), true, classLoader);
            if (!JavaPlugin.class.isAssignableFrom(mainClass)) {
                throw new IllegalArgumentException("main class does not extend JavaPlugin: " + description.getMain());
            }
            JavaPlugin plugin = (JavaPlugin) mainClass.getDeclaredConstructor().newInstance();
            File dataFolder = new File(bridge.getPluginsDir().toFile(), name);
            if (!dataFolder.exists() && !dataFolder.mkdirs()) {
                throw new IOException("cannot create data folder: " + dataFolder);
            }
            plugin.initialize(bridge, description, classLoader, dataFolder);
            plugin.onLoad();
            bridge.registerPermissions(description);
            registerCommands(plugin, description);
            plugin.onEnable();
            plugin.setEnabled(true);
            bridge.registerPlugin(plugin);
            classLoaders.add(classLoader);
            loadedOrder.add(plugin);
            logger.info("enabled " + name + " " + description.getVersion());
        } catch (ClassNotFoundException | InstantiationException | IllegalAccessException
                 | InvocationTargetException | NoSuchMethodException | IOException | RuntimeException ex) {
            Throwable cause = ex instanceof InvocationTargetException invocation
                    ? invocation.getTargetException() : ex;
            bridge.addFailedPlugin(name + ": " + cause);
            logger.log(Level.WARNING, "failed to enable plugin " + name, cause);
        }
    }

    private void registerCommands(JavaPlugin plugin, PluginDescriptionFile description) {
        for (Map.Entry<String, Map<String, Object>> entry : description.getCommands().entrySet()) {
            BridgeCommand command = new BridgeCommand(plugin, entry.getKey(), plugin, plugin);
            Map<String, Object> meta = entry.getValue();
            command.setDescription(Json.asString(meta.get("description"), ""));
            command.setUsage(Json.asString(meta.get("usage"), "/" + entry.getKey()));
            command.setPermission(Json.asString(meta.get("permission"), ""));
            List<String> aliases = new ArrayList<>();
            Object rawAliases = meta.get("aliases");
            if (rawAliases instanceof List<?> list) {
                for (Object alias : list) if (alias != null) aliases.add(String.valueOf(alias));
            } else if (rawAliases instanceof String text && !text.isBlank()) {
                aliases.add(text.trim());
            }
            command.setAliases(aliases);
            bridge.registerCommand(command);
        }
    }

    /** Disable plugins in reverse enable order (best effort). */
    public void disableAll() {
        for (int i = loadedOrder.size() - 1; i >= 0; i--) {
            JavaPlugin plugin = loadedOrder.get(i);
            try {
                plugin.onDisable();
            } catch (Throwable ex) {
                logger.log(Level.WARNING, "onDisable failed for " + plugin.getName(), ex);
            }
            plugin.setEnabled(false);
        }
        loadedOrder.clear();
        for (PluginClassLoader loader : classLoaders) {
            try { loader.close(); } catch (IOException ignored) { /* best effort */ }
        }
        classLoaders.clear();
    }
}
