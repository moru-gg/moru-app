import java.awt.event.WindowAdapter;
import java.awt.event.WindowEvent;
import java.io.File;
import java.io.FileWriter;
import java.io.IOException;
import java.text.SimpleDateFormat;
import java.util.Date;
import java.util.concurrent.CountDownLatch;
import javax.swing.JFrame;

/**
 * StandIn --gameDir <folder> <loads> <saves>: a window that moru takes for the game of the pack in that folder, so that its buttons can be tried without
 * a game. It is loaded after so many seconds, and takes so many to save once it is asked to close, which it hears only when it is loaded. -1 is never.
 */
public final class StandIn {
    private static File log;

    public static void main(String[] words) throws Exception {
        final CountDownLatch loaded = new CountDownLatch(1);
        final int loads = Integer.parseInt(words[2]);
        final int saves = Integer.parseInt(words[3]);
        log = new File(words[1], "logs/latest.log");
        log.getParentFile().mkdirs();
        new FileWriter(log).close();

        JFrame window = new JFrame("Stand-in");
        window.setBounds(420, 330, 480, 300);
        window.setDefaultCloseOperation(JFrame.DO_NOTHING_ON_CLOSE);
        window.addWindowListener(new WindowAdapter() {
            // The window doesn't answer meanwhile, as that of a game.
            @Override
            public void windowClosing(WindowEvent event) {
                try {
                    loaded.await();
                    say("Stopping!");
                    pause(saves);
                    say("Saving worlds");
                } catch (InterruptedException | IOException e) {
                    System.exit(2);
                }
                System.exit(0);
            }
        });
        window.setVisible(true);
        say("Backend library: LWJGL version 3.3.1");
        pause(loads);
        say("Sound engine started");
        loaded.countDown();
    }

    private static void pause(int seconds) throws InterruptedException {
        Thread.sleep(seconds < 0 ? Long.MAX_VALUE : seconds * 1000L);
    }

    private static synchronized void say(String words) throws IOException {
        try (FileWriter to = new FileWriter(log, true)) {
            to.write("[" + new SimpleDateFormat("HH:mm:ss").format(new Date()) + "] [Render thread/INFO]: " + words + "\n");
        }
    }
}
