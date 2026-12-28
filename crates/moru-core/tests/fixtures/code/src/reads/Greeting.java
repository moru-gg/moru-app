package reads;

import java.util.Properties;
import net.minecraft.network.chat.Component;

/** Settings with a library of the mod's own: their name and what they are at first are said together. */
public class Greeting {
    static final OwnConfig.Entry HELLO = new OwnConfig().entry("hello_message", "Hello there, traveller");

    static Component hello() {
        return Component.literal(HELLO.get());
    }

    static class OwnConfig {
        final Properties written = new Properties();

        Entry entry(String name, String first) {
            return new Entry(this, name, first);
        }

        static class Entry {
            final OwnConfig config;
            final String name;
            final String first;

            Entry(OwnConfig config, String name, String first) {
                this.config = config;
                this.name = name;
                this.first = first;
            }

            String get() {
                String now = config.written.getProperty(name);
                return now == null ? first : now;
            }
        }
    }
}
