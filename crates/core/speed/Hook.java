package packyard.speed;

/** What the game calls for every frame while it is measured. Loaded where all of its code can see it. */
public final class Hook {
    private static final int MOST = 1 << 18;

    static volatile boolean on;
    /** The thread that shows the frames. */
    static volatile Thread thread;
    static long[] times;
    static volatile int count;

    private Hook() {}

    static void start() {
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
