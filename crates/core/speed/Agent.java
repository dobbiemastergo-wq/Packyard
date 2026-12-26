package packyard.speed;

import java.io.BufferedWriter;
import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.OutputStreamWriter;
import java.io.PrintWriter;
import java.io.StringWriter;
import java.io.Writer;
import java.lang.instrument.ClassFileTransformer;
import java.lang.instrument.Instrumentation;
import java.net.URLDecoder;
import java.security.ProtectionDomain;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/**
 * Runs inside the game for as long as it measures: it counts frames, and looks 50 times a
 * second at what the game is doing. Afterwards the game's code is as it was.
 *
 * <p>Its options are the milliseconds to measure and the file for the result, whose name is
 * encoded as in a web address. It stops early when there is a file with that name and ".stop".
 */
public final class Agent {
    private static final int LOOK_EVERY = 20;
    /** Changing the code of the game takes a moment, which shouldn't count. */
    private static final int SETTLE = 1000;

    /** How each version of the game shows a frame: the class, the method and its parameters. */
    private static final String[][] SHOWS = {
        {"org.lwjgl.glfw.GLFW", "glfwSwapBuffers", "(J)V"},
        {"org.lwjgl.vulkan.KHRSwapchain", "nvkQueuePresentKHR", "(Lorg/lwjgl/vulkan/VkQueue;J)I"},
        {"org.lwjgl.sdl.SDLVideo", "SDL_GL_SwapWindow", "(J)Z"},
        {"org.lwjgl.opengl.Display", "update", "(Z)V"},
    };

    private static boolean busy;

    private Agent() {}

    public static void agentmain(String options, final Instrumentation game) throws Exception {
        int comma = options.indexOf(',');
        final long time = Long.parseLong(options.substring(0, comma));
        final File out = new File(URLDecoder.decode(options.substring(comma + 1), "UTF-8"));
        Thread thread = new Thread("Packyard speed") {
            @Override
            public void run() {
                synchronized (Agent.class) {
                    if (busy) return;
                    busy = true;
                }
                String result;
                try {
                    result = measure(game, time, new File(out.getPath() + ".stop"));
                } catch (Throwable error) {
                    StringWriter text = new StringWriter();
                    error.printStackTrace(new PrintWriter(text));
                    result = "error " + text;
                }
                try {
                    write(out, result);
                } catch (IOException ignored) {
                    // Packyard notices that nothing came.
                }
                synchronized (Agent.class) {
                    busy = false;
                }
            }
        };
        thread.setDaemon(true);
        thread.start();
    }

    private static void write(File out, String text) throws IOException {
        File half = new File(out.getPath() + ".half");
        Writer writer = new BufferedWriter(new OutputStreamWriter(new FileOutputStream(half), "UTF-8"));
        try {
            writer.write(text);
        } finally {
            writer.close();
        }
        if (!half.renameTo(out)) throw new IOException("Couldn't rename " + half);
    }

    private static String measure(Instrumentation game, long time, File stop) throws Exception {
        final List<Class<?>> shows = new ArrayList<Class<?>>();
        for (Class<?> loaded : game.getAllLoadedClasses()) {
            for (String[] show : SHOWS) {
                if (loaded.getName().equals(show[0]) && canCall(loaded)) shows.add(loaded);
            }
        }
        final Throwable[] failed = new Throwable[1];
        ClassFileTransformer transformer = new ClassFileTransformer() {
            @Override
            public byte[] transform(
                    ClassLoader loader, String name, Class<?> old, ProtectionDomain domain, byte[] code) {
                if (!shows.contains(old)) return null;
                try {
                    for (String[] show : SHOWS) {
                        if (old.getName().equals(show[0])) return Patch.callFirst(code, show[1], show[2]);
                    }
                } catch (Throwable error) {
                    failed[0] = error;
                }
                return null;
            }
        };
        Class<?>[] changed = shows.toArray(new Class<?>[0]);
        if (changed.length == 0) return "error no way to show frames found";
        game.addTransformer(transformer, true);
        try {
            game.retransformClasses(changed);
            if (failed[0] != null) throw new IllegalStateException(failed[0]);
            Thread.sleep(SETTLE);
            return look(time, stop);
        } finally {
            Hook.on = false;
            game.removeTransformer(transformer);
            game.retransformClasses(changed);
            Hook.times = null;
            Hook.thread = null;
        }
    }

    /** Whether the game would find the code to call. If it didn't, it would crash. */
    private static boolean canCall(Class<?> from) {
        try {
            return Class.forName(Hook.class.getName(), false, from.getClassLoader()) == Hook.class;
        } catch (Throwable error) {
            return false;
        }
    }

    private static String look(long time, File stop) throws InterruptedException {
        Map<String, Integer> names = new HashMap<String, Integer>();
        StringBuilder list = new StringBuilder();
        StringBuilder looks = new StringBuilder();
        Hook.start();
        long start = System.nanoTime();
        for (int turn = 0; System.nanoTime() - start < time * 1000000L; turn++) {
            Thread.sleep(LOOK_EVERY);
            if (turn % 10 == 0 && stop.exists()) return "error stopped";
            Thread[] all = new Thread[Thread.activeCount() + 100];
            int count = threads(all);
            Thread shows = Hook.thread;
            Thread draws = null;
            Thread world = null;
            for (int i = 0; i < count; i++) {
                String name = all[i].getName();
                if (name.equals("Render thread") || name.equals("Client thread")) draws = all[i];
                if (name.equals("Server thread")) world = all[i];
            }
            see('d', draws != null ? draws : shows, names, list, looks);
            see('w', world, names, list, looks);
        }
        Hook.on = false;
        StringBuilder result = new StringBuilder("packyard-speed 1\nframes");
        for (int i = 1; i < Hook.count; i++) {
            result.append(' ').append((Hook.times[i] - Hook.times[i - 1]) / 1000);
        }
        return result.append('\n').append(list).append(looks).append("end\n").toString();
    }

    private static int threads(Thread[] all) {
        ThreadGroup group = Thread.currentThread().getThreadGroup();
        while (group.getParent() != null) group = group.getParent();
        return group.enumerate(all, true);
    }

    /** Writes down which code a thread is in, the innermost first. */
    private static void see(
            char kind, Thread thread, Map<String, Integer> names, StringBuilder list, StringBuilder looks) {
        if (thread == null) return;
        StackTraceElement[] stack = thread.getStackTrace();
        if (stack.length == 0) return;
        looks.append(kind);
        for (StackTraceElement frame : stack) {
            String name = frame.getClassName() + ' ' + frame.getMethodName();
            Integer number = names.get(name);
            if (number == null) {
                number = names.size();
                names.put(name, number);
                list.append("n ").append(name).append('\n');
            }
            looks.append(' ').append(number);
        }
        looks.append('\n');
    }
}
