package packyard.speed;

import com.sun.tools.attach.VirtualMachine;

/** Packyard runs this next to the game: it asks the Java of the game to load {@link Agent}. */
public final class Attach {
    private Attach() {}

    /** The number of the game's process, this jar, and the options of the agent. */
    public static void main(String[] args) throws Exception {
        VirtualMachine game = VirtualMachine.attach(args[0]);
        try {
            game.loadAgent(args[1], args[2]);
        } finally {
            game.detach();
        }
    }
}
