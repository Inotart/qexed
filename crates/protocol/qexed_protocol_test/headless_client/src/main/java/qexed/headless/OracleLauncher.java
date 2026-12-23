package qexed.headless;

import java.lang.reflect.Method;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** 引导器：把驱动与指定版本原版运行库放进同一个 ClassLoader，避免 Netty/Gson 版本分裂。 */
public final class OracleLauncher {
    public static void main(String[] args) throws Exception {
        if (args.length != 1) {
            System.err.println("usage: OracleLauncher <config.txt>");
            System.exit(2);
            return;
        }
        Map<String, String> cfg = new HashMap<>();
        for (String line : Files.readAllLines(Path.of(args[0]), StandardCharsets.UTF_8)) {
            int i = line.indexOf('=');
            if (i > 0) cfg.put(line.substring(0, i).trim(), line.substring(i + 1).trim());
        }
        Path runtimeDir = Path.of(cfg.get("runtimeDir"));
        Path driverDir = Path.of(cfg.get("driverDir"));
        List<URL> urls = new ArrayList<>();
        try (var s = Files.list(runtimeDir)) {
            for (Path p : s.filter(p -> p.toString().endsWith(".jar")).sorted().toList()) {
                urls.add(p.toUri().toURL());
            }
        }
        try (var s = Files.list(driverDir)) {
            for (Path p : s.filter(p -> p.toString().endsWith(".jar")).sorted().toList()) {
                String n = p.getFileName().toString();
                // 优先使用版本自带 Netty；仅当运行库缺 Netty 时补驱动自带的。
                if (n.startsWith("netty-") && hasNetty(runtimeDir)) continue;
                urls.add(p.toUri().toURL());
            }
        }
        try (URLClassLoader loader = new URLClassLoader(urls.toArray(new URL[0]), ClassLoader.getPlatformClassLoader())) {
            Class<?> main = Class.forName("qexed.headless.VanillaFrameOracle", true, loader);
            Method m = main.getMethod("main", String[].class);
            m.invoke(null, (Object) args);
        }
    }

    private static boolean hasNetty(Path dir) throws Exception {
        try (var s = Files.list(dir)) {
            return s.anyMatch(p -> p.getFileName().toString().startsWith("netty-buffer-"));
        }
    }
}
