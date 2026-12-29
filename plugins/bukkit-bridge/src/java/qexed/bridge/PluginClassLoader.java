package qexed.bridge;

import java.net.URL;
import java.net.URLClassLoader;
import java.util.List;

/** Per-plugin URLClassLoader with sibling cross-plugin API delegation (Paper-like). */
public final class PluginClassLoader extends URLClassLoader {
    private final String pluginName;
    private Bridge bridge;

    public PluginClassLoader(String pluginName, URL[] urls, ClassLoader parent) {
        super(urls, parent);
        this.pluginName = pluginName;
    }

    public String getPluginName() { return pluginName; }

    public void setBridge(Bridge bridge) { this.bridge = bridge; }

    @Override
    protected Class<?> loadClass(String name, boolean resolve) throws ClassNotFoundException {
        synchronized (getClassLoadingLock(name)) {
            Class<?> loaded = findLoadedClass(name);
            if (loaded == null) {
                loaded = resolveClassFrom(name);
            }
            if (resolve) resolveClass(loaded);
            return loaded;
        }
    }

    private Class<?> resolveClassFrom(String name) throws ClassNotFoundException {
        // JDK 与桥 API 必须由父加载器提供，保证全插件同一份类定义。
        if (name.startsWith("java.") || name.startsWith("javax.")
                || name.startsWith("org.bukkit.") || name.startsWith("qexed.bridge.")
                || name.startsWith("io.papermc.paper.") || name.startsWith("org.slf4j.")) {
            return super.loadClass(name, false);
        }
        // 插件自身类优先（child-first，隔离各自 shaded 依赖）。
        try {
            return findClass(name);
        } catch (ClassNotFoundException ignored) {
            /* try siblings */
        }
        // 跨插件 API（如 com.qexed.pyrpc.api.EventCodec）：通过兄弟 loadClass（内部 findLoadedClass 去重）。
        if (bridge != null) {
            for (PluginClassLoader sibling : bridge.classLoaders()) {
                if (sibling == this) continue;
                try {
                    return sibling.loadClass(name, false);
                } catch (ClassNotFoundException ignored) {
                    /* next sibling */
                }
            }
        }
        return super.loadClass(name, false);
    }
}
