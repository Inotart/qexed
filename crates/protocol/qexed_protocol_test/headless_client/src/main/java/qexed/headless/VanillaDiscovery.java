package qexed.headless;

import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Path;
import java.util.*;
import java.util.jar.*;
import org.objectweb.asm.*;

/** 用 ASM 在任意版本原版客户端 jar 中定位网络栈关键类（不依赖编译期 MC 类名）。 */
public final class VanillaDiscovery {
    public static final class ClassInfo {
        public String name;
        public String superName;
        public List<String> interfaces = new ArrayList<>();
        public int access;
        public List<String> methods = new ArrayList<>();
        public List<String> descMethods = new ArrayList<>();
        public List<String> descFields = new ArrayList<>();
        public List<String> fieldNames = new ArrayList<>();
        public int enumConstantCount;
    }

    public static List<ClassInfo> scanJar(Path jar) throws IOException {
        List<ClassInfo> result = new ArrayList<>();
        try (JarFile jf = new JarFile(jar.toFile())) {
            Enumeration<JarEntry> entries = jf.entries();
            while (entries.hasMoreElements()) {
                JarEntry e = entries.nextElement();
                if (!e.getName().endsWith(".class")) continue;
                try (InputStream in = jf.getInputStream(e)) {
                    ClassReader cr = new ClassReader(in);
                    ClassInfo ci = new ClassInfo();
                    cr.accept(new ClassVisitor(Opcodes.ASM9) {
                        @Override
                        public void visit(int version, int access, String name, String signature,
                                          String superName, String[] interfaces) {
                            ci.access = access;
                            ci.name = name.replace('/', '.');
                            ci.superName = superName == null ? null : superName.replace('/', '.');
                            if (interfaces != null) {
                                for (String i : interfaces) ci.interfaces.add(i.replace('/', '.'));
                            }
                        }

                        @Override
                        public FieldVisitor visitField(int access, String name, String descriptor,
                                                       String signature, Object value) {
                            ci.descFields.add(descriptor);
                            ci.fieldNames.add(name);
                            if ((access & Opcodes.ACC_ENUM) != 0 && (access & Opcodes.ACC_STATIC) != 0) {
                                ci.enumConstantCount++;
                            }
                            return null;
                        }

                        @Override
                        public MethodVisitor visitMethod(int access, String name, String descriptor,
                                                         String signature, String[] exceptions) {
                            ci.methods.add(name);
                            ci.descMethods.add(name + descriptor);
                            return null;
                        }
                    }, ClassReader.SKIP_CODE | ClassReader.SKIP_DEBUG | ClassReader.SKIP_FRAMES);
                    result.add(ci);
                }
            }
        }
        return result;
    }

    public static void main(String[] args) throws Exception {
        for (String a : args) {
            Path jar = Path.of(a);
            List<ClassInfo> classes = scanJar(jar);
            Map<String, ClassInfo> byName = new HashMap<>();
            for (ClassInfo c : classes) byName.put(c.name, c);
            System.out.println("JAR=" + jar.getFileName() + " CLASSES=" + classes.size());
            // 统计继承链深度，找 Packet 基类（大量子类）
            Map<String, Integer> subCount = new HashMap<>();
            for (ClassInfo c : classes) {
                String p = c.superName;
                int depth = 0;
                while (p != null && depth < 12) {
                    subCount.merge(p, 1, Integer::sum);
                    ClassInfo parent = byName.get(p);
                    p = parent == null ? null : parent.superName;
                    depth++;
                }
            }
            List<Map.Entry<String, Integer>> roots = new ArrayList<>(subCount.entrySet());
            roots.sort((x, y) -> Integer.compare(y.getValue(), x.getValue()));
            System.out.println("  PACKET_BASE_CANDIDATES:");
            for (int i = 0; i < Math.min(6, roots.size()); i++) {
                ClassInfo c = byName.get(roots.get(i).getKey());
                System.out.println("    " + roots.get(i).getKey() + " descendants=" + roots.get(i).getValue()
                        + " methods=" + (c == null ? "EXTERNAL" : c.descMethods));
            }
            // 找含 Map<Integer, Class> 或 Int2ObjectMap 的协议注册表
            System.out.println("  PROTOCOL_REGISTRY_CANDIDATES:");
            for (ClassInfo c : classes) {
                boolean mapField = c.descFields.stream().anyMatch(d ->
                        d.contains("Ljava/util/Map;") || d.contains("Int2ObjectMap") || d.contains("BiMap"));
                boolean enumish = (c.access & Opcodes.ACC_ENUM) != 0 || c.name.contains("Protocol");
                if (mapField && enumish) {
                    System.out.println("    " + c.name + " enumConsts=" + c.enumConstantCount
                            + " fields=" + c.descFields.stream().filter(d ->
                                    d.contains("Map")).distinct().toList()
                            + " methods=" + c.descMethods.stream().limit(12).toList());
                }
            }
            // 找 Netty 连接管理器：含 io.netty.channel.Channel 字段与 crypto 字段
            System.out.println("  CONNECTION_CANDIDATES:");
            for (ClassInfo c : classes) {
                boolean chan = c.descFields.stream().anyMatch(d -> d.contains("io/netty/channel/Channel"));
                boolean crypto = c.descMethods.stream().anyMatch(m -> m.contains("SecretKey") || m.contains("Cipher"));
                if (chan && crypto) {
                    System.out.println("    " + c.name + " fields=" + c.descFields.stream()
                            .filter(d -> d.contains("Channel") || d.contains("Cipher") || d.contains("SecretKey"))
                            .distinct().toList() + " methods=" + c.descMethods.stream()
                            .filter(m -> m.contains("Cipher") || m.contains("SecretKey") || m.contains("Compression")
                                    || m.toLowerCase().contains("encrypt") || m.contains("Packet"))
                            .limit(15).toList());
                }
            }
        }
    }
}
