package org.lwjgl.glfw;

/** Stands in for the part of LWJGL that shows a frame, which measuring watches. */
public class GLFW {
    public static void glfwSwapBuffers(long window) {
        if (window < 0) {
            System.out.print(window);
        }
    }
}
