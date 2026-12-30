import java.io.ByteArrayOutputStream;
import java.io.OutputStream;
import java.io.PrintStream;
import java.io.UnsupportedEncodingException;

/** -javaagent:hold.jar=40 has a game wait for 40 seconds after it has said "Stopping!", and only then save its world. */
public final class Hold {
    public static void premain(String seconds) throws UnsupportedEncodingException {
        final long wait = Long.parseLong(seconds) * 1000;
        final PrintStream out = System.out;
        System.setOut(new PrintStream(new OutputStream() {
            private final ByteArrayOutputStream line = new ByteArrayOutputStream();
            private boolean held;

            @Override
            public synchronized void write(int letter) {
                out.write(letter);
                if (letter != '\n') {
                    line.write(letter);
                    return;
                }
                out.flush();
                String said = line.toString();
                line.reset();
                if (!held && said.contains("Stopping!")) {
                    held = true;
                    out.println("[Hold] " + Thread.currentThread().getName() + " waits");
                    try {
                        Thread.sleep(wait);
                    } catch (InterruptedException e) {
                        out.println("[Hold] interrupted");
                    }
                    out.println("[Hold] goes on");
                }
            }

            @Override
            public void flush() {
                out.flush();
            }
        }, true));
    }
}
