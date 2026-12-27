package qexed.bridge;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/** Dependency-free JSON parser and writer for bridge frames and batch payloads. */
public final class Json {
    private Json() {}

    public static Map<String, Object> map() { return new LinkedHashMap<>(); }

    public static Object parse(String text) {
        Parser parser = new Parser(text);
        Object value = parser.parseValue();
        parser.skipWhitespace();
        if (parser.pos != parser.text.length()) {
            throw new IllegalArgumentException("trailing JSON at " + parser.pos);
        }
        return value;
    }

    @SuppressWarnings("unchecked")
    public static Map<String, Object> asMap(Object value) {
        if (value instanceof Map<?, ?> map) return (Map<String, Object>) map;
        return map();
    }

    @SuppressWarnings("unchecked")
    public static List<Object> asList(Object value) {
        if (value instanceof List<?> list) return (List<Object>) list;
        return new ArrayList<>();
    }

    public static String asString(Object value, String defaultValue) {
        return value == null ? defaultValue : String.valueOf(value);
    }

    public static int asInt(Object value, int defaultValue) {
        if (value instanceof Number n) return n.intValue();
        if (value instanceof String s) {
            try { return Integer.parseInt(s.trim()); } catch (NumberFormatException ignored) { /* fallback */ }
        }
        return defaultValue;
    }

    public static long asLong(Object value, long defaultValue) {
        if (value instanceof Number n) return n.longValue();
        if (value instanceof String s) {
            try { return Long.parseLong(s.trim()); } catch (NumberFormatException ignored) { /* fallback */ }
        }
        return defaultValue;
    }

    public static double asDouble(Object value, double defaultValue) {
        if (value instanceof Number n) return n.doubleValue();
        if (value instanceof String s) {
            try { return Double.parseDouble(s.trim()); } catch (NumberFormatException ignored) { /* fallback */ }
        }
        return defaultValue;
    }

    public static boolean asBool(Object value, boolean defaultValue) {
        if (value instanceof Boolean b) return b;
        if (value instanceof Number n) return n.intValue() != 0;
        if (value instanceof String s) return s.equalsIgnoreCase("true") || s.equals("1");
        return defaultValue;
    }

    public static byte[] asBytes(Object value) {
        List<Object> list = asList(value);
        byte[] bytes = new byte[list.size()];
        for (int i = 0; i < list.size(); i++) {
            bytes[i] = (byte) (asInt(list.get(i), 0) & 0xff);
        }
        return bytes;
    }

    public static List<Object> bytesToList(byte[] bytes) {
        List<Object> out = new ArrayList<>(bytes.length);
        for (byte b : bytes) out.add((int) (b & 0xff));
        return out;
    }

    public static String stringify(Object value) {
        StringBuilder out = new StringBuilder();
        write(value, out);
        return out.toString();
    }

    private static void write(Object value, StringBuilder out) {
        if (value == null) {
            out.append("null");
        } else if (value instanceof Boolean b) {
            out.append(b ? "true" : "false");
        } else if (value instanceof Number n) {
            out.append(n.toString());
        } else if (value instanceof String s) {
            writeString(s, out);
        } else if (value instanceof Map<?, ?> map) {
            out.append('{');
            boolean first = true;
            for (Map.Entry<?, ?> entry : map.entrySet()) {
                if (!first) out.append(',');
                first = false;
                writeString(String.valueOf(entry.getKey()), out);
                out.append(':');
                write(entry.getValue(), out);
            }
            out.append('}');
        } else if (value instanceof List<?> list) {
            out.append('[');
            for (int i = 0; i < list.size(); i++) {
                if (i > 0) out.append(',');
                write(list.get(i), out);
            }
            out.append(']');
        } else if (value instanceof Object[] array) {
            write(List.of(array), out);
        } else if (value instanceof byte[] bytes) {
            write(bytesToList(bytes), out);
        } else {
            writeString(String.valueOf(value), out);
        }
    }

    private static void writeString(String s, StringBuilder out) {
        out.append('"');
        for (int i = 0; i < s.length(); i++) {
            char c = s.charAt(i);
            switch (c) {
                case '"' -> out.append("\\\"");
                case '\\' -> out.append("\\\\");
                case '\n' -> out.append("\\n");
                case '\r' -> out.append("\\r");
                case '\t' -> out.append("\\t");
                case '\b' -> out.append("\\b");
                case '\f' -> out.append("\\f");
                default -> {
                    if (c < 0x20) out.append(String.format("\\u%04x", (int) c));
                    else out.append(c);
                }
            }
        }
        out.append('"');
    }

    private static final class Parser {
        private final String text;
        private int pos;

        Parser(String text) { this.text = text == null ? "" : text; }

        void skipWhitespace() {
            while (pos < text.length() && Character.isWhitespace(text.charAt(pos))) pos++;
        }

        Object parseValue() {
            skipWhitespace();
            if (pos >= text.length()) throw new IllegalArgumentException("unexpected end of JSON");
            char c = text.charAt(pos);
            return switch (c) {
                case '{' -> parseObject();
                case '[' -> parseArray();
                case '"' -> parseString();
                case 't' -> parseLiteral("true", Boolean.TRUE);
                case 'f' -> parseLiteral("false", Boolean.FALSE);
                case 'n' -> parseLiteral("null", null);
                default -> parseNumber();
            };
        }

        private Object parseLiteral(String literal, Object value) {
            if (!text.startsWith(literal, pos)) {
                throw new IllegalArgumentException("invalid literal at " + pos);
            }
            pos += literal.length();
            return value;
        }

        private Map<String, Object> parseObject() {
            pos++; // '{'
            Map<String, Object> result = map();
            skipWhitespace();
            if (pos < text.length() && text.charAt(pos) == '}') { pos++; return result; }
            while (true) {
                skipWhitespace();
                if (pos >= text.length() || text.charAt(pos) != '"') {
                    throw new IllegalArgumentException("expected object key at " + pos);
                }
                String key = parseString();
                skipWhitespace();
                if (pos >= text.length() || text.charAt(pos) != ':') {
                    throw new IllegalArgumentException("expected ':' at " + pos);
                }
                pos++;
                result.put(key, parseValue());
                skipWhitespace();
                if (pos >= text.length()) throw new IllegalArgumentException("unterminated object");
                char c = text.charAt(pos++);
                if (c == '}') return result;
                if (c != ',') throw new IllegalArgumentException("expected ',' or '}' at " + (pos - 1));
            }
        }

        private List<Object> parseArray() {
            pos++; // '['
            List<Object> result = new ArrayList<>();
            skipWhitespace();
            if (pos < text.length() && text.charAt(pos) == ']') { pos++; return result; }
            while (true) {
                result.add(parseValue());
                skipWhitespace();
                if (pos >= text.length()) throw new IllegalArgumentException("unterminated array");
                char c = text.charAt(pos++);
                if (c == ']') return result;
                if (c != ',') throw new IllegalArgumentException("expected ',' or ']' at " + (pos - 1));
            }
        }

        private String parseString() {
            pos++; // '"'
            StringBuilder out = new StringBuilder();
            while (pos < text.length()) {
                char c = text.charAt(pos++);
                if (c == '"') return out.toString();
                if (c != '\\') { out.append(c); continue; }
                if (pos >= text.length()) throw new IllegalArgumentException("unterminated escape");
                char esc = text.charAt(pos++);
                switch (esc) {
                    case '"' -> out.append('"');
                    case '\\' -> out.append('\\');
                    case '/' -> out.append('/');
                    case 'b' -> out.append('\b');
                    case 'f' -> out.append('\f');
                    case 'n' -> out.append('\n');
                    case 'r' -> out.append('\r');
                    case 't' -> out.append('\t');
                    case 'u' -> {
                        if (pos + 4 > text.length()) throw new IllegalArgumentException("short unicode escape");
                        out.append((char) Integer.parseInt(text.substring(pos, pos + 4), 16));
                        pos += 4;
                    }
                    default -> throw new IllegalArgumentException("invalid escape \\" + esc);
                }
            }
            throw new IllegalArgumentException("unterminated string");
        }

        private Number parseNumber() {
            int start = pos;
            while (pos < text.length() && "-+0123456789.eE".indexOf(text.charAt(pos)) >= 0) pos++;
            String token = text.substring(start, pos);
            if (token.isEmpty()) throw new IllegalArgumentException("invalid number at " + pos);
            if (token.indexOf('.') < 0 && token.indexOf('e') < 0 && token.indexOf('E') < 0) {
                try { return Long.parseLong(token); } catch (NumberFormatException ignored) { /* fall through */ }
            }
            try { return Double.parseDouble(token); }
            catch (NumberFormatException ex) { throw new IllegalArgumentException("invalid number: " + token, ex); }
        }
    }
}
