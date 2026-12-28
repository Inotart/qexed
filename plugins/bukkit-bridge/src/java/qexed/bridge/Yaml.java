package qexed.bridge;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Minimal YAML subset parser/emitter for plugin.yml and config.yml (no SnakeYAML). */
public final class Yaml {
    private Yaml() {}

    public static Map<String, Object> parse(String content) {
        Map<String, Object> root = new LinkedHashMap<>();
        if (content == null || content.isBlank()) return root;
        List<Line> lines = new ArrayList<>();
        int index = 0;
        for (String raw : content.split("\\r?\\n", -1)) {
            index++;
            String stripped = stripComment(raw);
            if (stripped == null || stripped.isBlank()) continue;
            int indent = 0;
            while (indent < stripped.length() && stripped.charAt(indent) == ' ') indent++;
            String text = stripped.substring(indent).trim();
            if (text.isEmpty()) continue;
            lines.add(new Line(indent, text, index));
        }
        if (lines.isEmpty()) return root;
        parseBlock(lines, 0, lines.get(0).indent, root);
        return root;
    }

    private static void parseBlock(List<Line> lines, int start, int indent, Map<String, Object> target) {
        int i = start;
        while (i < lines.size()) {
            Line line = lines.get(i);
            if (line.indent < indent) return;
            if (line.indent > indent) { i++; continue; }
            if (line.text.startsWith("- ")) {
                // Sequence under a map key is handled by the caller; skip stray items.
                i++;
                continue;
            }
            int colon = findSeparator(line.text);
            if (colon < 0) { i++; continue; }
            String key = unquote(line.text.substring(0, colon).trim());
            String value = line.text.substring(colon + 1).trim();
            if (value.isEmpty()) {
                int next = nextLine(lines, i + 1);
                if (next < lines.size() && lines.get(next).indent > indent) {
                    if (lines.get(next).text.startsWith("- ")) {
                        target.put(key, parseSequence(lines, next, lines.get(next).indent));
                        i = skipBlock(lines, next, lines.get(next).indent);
                    } else {
                        Map<String, Object> nested = new LinkedHashMap<>();
                        parseBlock(lines, next, lines.get(next).indent, nested);
                        target.put(key, nested);
                        i = skipBlock(lines, next, lines.get(next).indent);
                    }
                } else if (next < lines.size() && lines.get(next).indent == indent
                        && lines.get(next).text.startsWith("- ")) {
                    target.put(key, parseSequence(lines, next, indent));
                    i = skipBlock(lines, next, indent);
                } else {
                    target.put(key, new LinkedHashMap<String, Object>());
                    i++;
                }
            } else {
                target.put(key, parseScalarOrInline(value));
                i++;
            }
        }
    }

    private static List<Object> parseSequence(List<Line> lines, int start, int indent) {
        List<Object> result = new ArrayList<>();
        int i = start;
        while (i < lines.size()) {
            Line line = lines.get(i);
            if (line.indent < indent) break;
            if (line.indent > indent) { i++; continue; }
            if (!line.text.startsWith("- ")) break;
            String item = line.text.substring(2).trim();
            if (item.isEmpty()) {
                int next = nextLine(lines, i + 1);
                if (next < lines.size() && lines.get(next).indent > indent) {
                    Map<String, Object> nested = new LinkedHashMap<>();
                    parseBlock(lines, next, lines.get(next).indent, nested);
                    result.add(nested);
                    i = skipBlock(lines, next, lines.get(next).indent);
                } else {
                    result.add(null);
                    i++;
                }
            } else {
                int colon = findSeparator(item);
                if (colon >= 0 && !isQuoted(item)) {
                    // Inline mapping item: "- key: value"
                    Map<String, Object> nested = new LinkedHashMap<>();
                    String key = unquote(item.substring(0, colon).trim());
                    String value = item.substring(colon + 1).trim();
                    nested.put(key, value.isEmpty() ? new LinkedHashMap<String, Object>() : parseScalarOrInline(value));
                    int next = nextLine(lines, i + 1);
                    if (next < lines.size() && lines.get(next).indent > indent) {
                        parseBlock(lines, next, lines.get(next).indent, nested);
                        i = skipBlock(lines, next, lines.get(next).indent);
                    } else {
                        i++;
                    }
                    result.add(nested);
                } else {
                    result.add(parseScalarOrInline(item));
                    i++;
                }
            }
        }
        return result;
    }

    private static int skipBlock(List<Line> lines, int start, int indent) {
        int i = start;
        while (i < lines.size()) {
            if (lines.get(i).indent < indent) break;
            i++;
        }
        return i;
    }

    private static int nextLine(List<Line> lines, int from) {
        return from;
    }

    private static int findSeparator(String text) {
        boolean quote = false;
        char quoteChar = 0;
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (quote) {
                if (c == quoteChar) quote = false;
            } else if (c == '"' || c == '\'') {
                quote = true;
                quoteChar = c;
            } else if (c == ':' && (i + 1 == text.length() || text.charAt(i + 1) == ' ' || text.charAt(i + 1) == '\t')) {
                return i;
            }
        }
        return -1;
    }

    private static boolean isQuoted(String text) {
        return text.length() >= 2 && ((text.startsWith("\"") && text.endsWith("\""))
                || (text.startsWith("'") && text.endsWith("'")));
    }

    private static String stripComment(String line) {
        boolean quote = false;
        char quoteChar = 0;
        for (int i = 0; i < line.length(); i++) {
            char c = line.charAt(i);
            if (quote) {
                if (c == quoteChar) quote = false;
            } else if (c == '"' || c == '\'') {
                quote = true;
                quoteChar = c;
            } else if (c == '#' && (i == 0 || line.charAt(i - 1) == ' ' || line.charAt(i - 1) == '\t')) {
                return line.substring(0, i);
            }
        }
        return line;
    }

    private static String unquote(String text) {
        if (isQuoted(text)) return text.substring(1, text.length() - 1);
        return text;
    }

    private static Object parseScalarOrInline(String raw) {
        String text = raw.trim();
        if (text.startsWith("[") && text.endsWith("]")) {
            String inner = text.substring(1, text.length() - 1).trim();
            List<Object> out = new ArrayList<>();
            if (!inner.isEmpty()) {
                for (String part : splitInline(inner)) {
                    out.add(parseScalarOrInline(part));
                }
            }
            return out;
        }
        if (text.startsWith("{") && text.endsWith("}")) {
            String inner = text.substring(1, text.length() - 1).trim();
            Map<String, Object> out = new LinkedHashMap<>();
            if (!inner.isEmpty()) {
                for (String part : splitInline(inner)) {
                    int colon = findSeparator(part);
                    if (colon < 0) continue;
                    out.put(unquote(part.substring(0, colon).trim()),
                            parseScalarOrInline(part.substring(colon + 1).trim()));
                }
            }
            return out;
        }
        if (isQuoted(text)) return unquote(text);
        if (text.equals("true") || text.equals("True") || text.equals("TRUE")) return Boolean.TRUE;
        if (text.equals("false") || text.equals("False") || text.equals("FALSE")) return Boolean.FALSE;
        if (text.equals("null") || text.equals("~")) return null;
        try {
            if (!text.contains(".") && !text.contains("e") && !text.contains("E")) {
                return Integer.parseInt(text);
            }
            return Double.parseDouble(text);
        } catch (NumberFormatException ignored) {
            return text;
        }
    }

    private static List<String> splitInline(String text) {
        List<String> parts = new ArrayList<>();
        StringBuilder current = new StringBuilder();
        boolean quote = false;
        char quoteChar = 0;
        int depth = 0;
        for (int i = 0; i < text.length(); i++) {
            char c = text.charAt(i);
            if (quote) {
                current.append(c);
                if (c == quoteChar) quote = false;
            } else if (c == '"' || c == '\'') {
                quote = true;
                quoteChar = c;
                current.append(c);
            } else if (c == '[' || c == '{') {
                depth++;
                current.append(c);
            } else if (c == ']' || c == '}') {
                depth--;
                current.append(c);
            } else if (c == ',' && depth == 0) {
                parts.add(current.toString().trim());
                current.setLength(0);
            } else {
                current.append(c);
            }
        }
        if (!current.isEmpty()) parts.add(current.toString().trim());
        return parts;
    }

    public static String dump(Map<String, Object> values) {
        StringBuilder out = new StringBuilder();
        dumpMap(values, 0, out);
        return out.toString();
    }

    @SuppressWarnings("unchecked")
    private static void dumpMap(Map<String, Object> map, int indent, StringBuilder out) {
        for (Map.Entry<String, Object> entry : map.entrySet()) {
            Object value = entry.getValue();
            if (value instanceof Map<?, ?> nested) {
                indent(indent, out).append(formatScalar(entry.getKey())).append(":\n");
                dumpMap((Map<String, Object>) nested, indent + 2, out);
            } else if (value instanceof List<?> list) {
                indent(indent, out).append(formatScalar(entry.getKey())).append(":\n");
                for (Object item : list) {
                    indent(indent + 2, out).append("- ").append(formatScalar(item)).append('\n');
                }
            } else {
                indent(indent, out).append(formatScalar(entry.getKey())).append(": ")
                        .append(formatScalar(value)).append('\n');
            }
        }
    }

    private static StringBuilder indent(int spaces, StringBuilder out) {
        for (int i = 0; i < spaces; i++) out.append(' ');
        return out;
    }

    private static String formatScalar(Object value) {
        if (value == null) return "null";
        String text = String.valueOf(value);
        if (text.isEmpty() || text.contains(":") || text.contains("#") || text.contains("\n")
                || text.contains(",") || text.startsWith(" ") || text.endsWith(" ")
                || text.startsWith("[") || text.startsWith("{") || text.startsWith("- ")
                || text.equals("true") || text.equals("false") || text.equals("null") || isNumeric(text)) {
            return "\"" + text.replace("\\", "\\\\").replace("\"", "\\\"").replace("\n", "\\n") + "\"";
        }
        return text;
    }

    private static boolean isNumeric(String text) {
        try { Double.parseDouble(text); return true; }
        catch (NumberFormatException ignored) { return false; }
    }

    private record Line(int indent, String text, int number) {}
}
