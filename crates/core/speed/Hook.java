package packyard.speed;

/**
 * What the game calls for every frame while it is measured. All of the game's code has to see it,
 * so it has a jar of its own that only Java's first class loader reads. Fabric refuses a class that
 * is also on the ordinary class path, which the agent's jar is. Everything here is public, because
 * the agent is loaded by another loader.
 */
public final class Hook {
    private static final int MOST = 1 << 18;

    public static volatile boolean on;
    /** The thread that shows the frames. */
    public static volatile Thread thread;
    public static long[] times;
    public static volatile int count;

    private Hook() {}

    public static void start() {
        times = new long[MOST];
        count = 0;
        thread = null;
        on = true;
    }

    public static void frame() {
        if (!on) return;
        long now = System.nanoTime();
        int at = count;
        if (at < MOST) {
            times[at] = now;
            count = at + 1;
        }
        thread = Thread.currentThread();
    }
}
