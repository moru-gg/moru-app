package reads;

import com.google.gson.Gson;
import java.nio.file.Files;
import java.nio.file.Path;
import net.minecraft.network.chat.Component;
import reads.molang.runtime.value.StringValue;

/** The answer to a command calls a thing what whoever typed it calls it. */
public class TownCommand {
    static class Town {
        String id;
        String kind;
        String motto;
    }

    static Component answer() throws Exception {
        Town town = new Gson().fromJson(Files.newBufferedReader(Path.of("config/reads/town.json")), Town.class);
        return Say.that("Went to " + town.id);
    }
}

class Say {
    static Component that(String text) {
        return Component.literal(text);
    }

    static Component motto(TownCommand.Town town) {
        return Component.literal(town.motto);
    }

    static Component script(TownCommand.Town town) {
        return Component.literal(new StringValue(town.kind).asString());
    }
}
