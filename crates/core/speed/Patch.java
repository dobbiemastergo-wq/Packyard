package packyard.speed;

import java.io.ByteArrayInputStream;
import java.io.ByteArrayOutputStream;
import java.io.DataInputStream;
import java.io.DataOutputStream;
import java.io.IOException;

/** Changes a compiled class so that one of its methods first calls {@link Hook#frame()}. */
final class Patch {
    /** `invokestatic` with its two bytes, and a `nop`: a switch has to stay on a multiple of four. */
    private static final int ADDED = 4;

    private final DataInputStream in;
    private final ByteArrayOutputStream bytes = new ByteArrayOutputStream();
    private final DataOutputStream out = new DataOutputStream(bytes);
    private String[] texts;
    private int hook;

    private Patch(byte[] code) {
        in = new DataInputStream(new ByteArrayInputStream(code));
    }

    static byte[] callFirst(byte[] code, String method, String parameters) throws IOException {
        Patch patch = new Patch(code);
        patch.run(method, parameters);
        return patch.bytes.toByteArray();
    }

    private void run(String method, String parameters) throws IOException {
        copy(8);
        constants();
        copy(6);
        int interfaces = u2();
        copy(interfaces * 2);
        members(null, null);
        if (!members(method, parameters)) throw new IOException("No " + method + parameters);
        copy(in.available());
    }

    private void copy(int length) throws IOException {
        byte[] data = new byte[length];
        in.readFully(data);
        out.write(data);
    }

    private int u2() throws IOException {
        int value = in.readUnsignedShort();
        out.writeShort(value);
        return value;
    }

    private void constants() throws IOException {
        int count = in.readUnsignedShort();
        if (count + 6 > 0xffff) throw new IOException("Too many constants");
        out.writeShort(count + 6);
        texts = new String[count];
        for (int i = 1; i < count; i++) {
            int kind = in.readUnsignedByte();
            out.writeByte(kind);
            switch (kind) {
                case 1:
                    texts[i] = in.readUTF();
                    out.writeUTF(texts[i]);
                    break;
                case 3: case 4: case 9: case 10: case 11: case 12: case 17: case 18:
                    copy(4);
                    break;
                case 5: case 6:
                    copy(8);
                    i++; // These count twice.
                    break;
                case 7: case 8: case 16: case 19: case 20:
                    copy(2);
                    break;
                case 15:
                    copy(3);
                    break;
                default:
                    throw new IOException("Unknown constant " + kind);
            }
        }
        out.writeByte(1);
        out.writeUTF("packyard/speed/Hook");
        out.writeByte(7);
        out.writeShort(count);
        out.writeByte(1);
        out.writeUTF("frame");
        out.writeByte(1);
        out.writeUTF("()V");
        out.writeByte(12);
        out.writeShort(count + 2);
        out.writeShort(count + 3);
        out.writeByte(10);
        out.writeShort(count + 1);
        out.writeShort(count + 4);
        hook = count + 5;
    }

    /** Copies the fields or methods, and says whether it changed the one with this name. */
    private boolean members(String name, String type) throws IOException {
        boolean found = false;
        int count = u2();
        for (int i = 0; i < count; i++) {
            u2();
            boolean wanted = texts[u2()].equals(name) & texts[u2()].equals(type);
            int attributes = u2();
            for (int j = 0; j < attributes; j++) {
                String attribute = texts[u2()];
                int length = in.readInt();
                if (wanted && attribute.equals("Code")) {
                    found = true;
                    byte[] changed = code();
                    out.writeInt(changed.length);
                    out.write(changed);
                } else {
                    out.writeInt(length);
                    copy(length);
                }
            }
        }
        return found;
    }

    private byte[] code() throws IOException {
        ByteArrayOutputStream changed = new ByteArrayOutputStream();
        DataOutputStream to = new DataOutputStream(changed);
        to.writeShort(in.readUnsignedShort()); // Most values on the stack
        to.writeShort(in.readUnsignedShort()); // Most variables
        byte[] code = new byte[in.readInt()];
        in.readFully(code);
        to.writeInt(code.length + ADDED);
        to.writeByte(0xb8);
        to.writeShort(hook);
        to.writeByte(0);
        to.write(code);
        int handlers = in.readUnsignedShort();
        to.writeShort(handlers);
        for (int i = 0; i < handlers; i++) {
            for (int j = 0; j < 3; j++) to.writeShort(in.readUnsignedShort() + ADDED);
            to.writeShort(in.readUnsignedShort());
        }
        // Of what else is known about the code, Java only needs this one to run it. The
        // rest, such as line numbers, would have to move along.
        byte[] map = null;
        int mapName = 0;
        int attributes = in.readUnsignedShort();
        for (int i = 0; i < attributes; i++) {
            int name = in.readUnsignedShort();
            byte[] data = new byte[in.readInt()];
            in.readFully(data);
            if (texts[name].equals("StackMapTable")) {
                map = moved(data);
                mapName = name;
            }
        }
        to.writeShort(map == null ? 0 : 1);
        if (map != null) {
            to.writeShort(mapName);
            to.writeInt(map.length);
            to.write(map);
        }
        return changed.toByteArray();
    }

    /** Every place in the table counts from the one before, so only the first one moves. */
    private static byte[] moved(byte[] map) throws IOException {
        DataInputStream from = new DataInputStream(new ByteArrayInputStream(map));
        ByteArrayOutputStream result = new ByteArrayOutputStream();
        DataOutputStream to = new DataOutputStream(result);
        int count = from.readUnsignedShort();
        to.writeShort(count);
        if (count > 0) {
            int kind = from.readUnsignedByte();
            if (kind < 64) {
                to.writeByte(251);
                to.writeShort(kind + ADDED);
            } else if (kind < 128) {
                to.writeByte(247);
                to.writeShort(kind - 64 + ADDED);
            } else {
                to.writeByte(kind);
                to.writeShort(from.readUnsignedShort() + ADDED);
            }
        }
        byte[] rest = new byte[from.available()];
        from.readFully(rest);
        to.write(rest);
        return result.toByteArray();
    }
}
