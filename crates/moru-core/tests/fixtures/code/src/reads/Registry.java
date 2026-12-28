package reads;

import com.google.gson.Gson;
import com.google.gson.reflect.TypeToken;
import java.io.IOException;
import net.minecraft.server.packs.resources.Resource;
import net.minecraft.server.packs.resources.ResourceManager;

/** Reads all files of the folder that a class made from it names. */
interface Registry<T> {
    String folder();

    TypeToken<T> type();

    void add(T one);

    default void load(ResourceManager files) throws IOException {
        for (Resource file : files.listResources(folder(), name -> true).values()) {
            add(new Gson().fromJson(file.openAsReader(), type().getType()));
        }
    }
}
