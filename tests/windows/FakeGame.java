import java.util.List;
import javax.swing.JFrame;

/**
 * Stands in for Minecraft: a window with the same `--gameDir` argument. With
 * `--loading` it takes some seconds to open. It says so when it is open. With
 * `--frames` it shows frames like the game does, with `GLFW.java` next to it.
 */
public class FakeGame {
    public static void main(String[] args) throws Exception {
        int loading = List.of(args).indexOf("--loading");
        if (loading >= 0) {
            Thread.sleep(1000 * Integer.parseInt(args[loading + 1]));
        }
        JFrame window = new JFrame("Stand-in for Minecraft");
        window.setDefaultCloseOperation(JFrame.EXIT_ON_CLOSE);
        window.setSize(400, 200);
        window.setVisible(true);
        System.out.println("open");
        System.out.flush();
        if (List.of(args).contains("--frames")) {
            Thread.currentThread().setName("Render thread");
            var show = Class.forName("org.lwjgl.glfw.GLFW").getMethod("glfwSwapBuffers", long.class);
            while (window.isDisplayable()) {
                show.invoke(null, 1L);
                Thread.sleep(10);
            }
        }
    }
}
