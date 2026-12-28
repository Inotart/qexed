package qexed.bridge;

import java.net.URL;
import java.net.URLClassLoader;

/** Per-plugin URLClassLoader: parent is the bridge API loader, hiding host classes. */
public final class PluginClassLoader extends URLClassLoader {
    private final String pluginName;

    public PluginClassLoader(String pluginName, URL[] urls, ClassLoader parent) {
        super(urls, parent);
        this.pluginName = pluginName;
    }

    public String getPluginName() { return pluginName; }
}
