package reads;

import library.Texts;
import net.minecraft.network.chat.Component;
import net.minecraftforge.common.ForgeConfigSpec;

/** A class of another mod makes what is in the settings into something for the screen. */
public class Tips {
    static final ForgeConfigSpec.ConfigValue<String> TIP =
            new ForgeConfigSpec.Builder().define("tip", "Drink some water");

    static Component tip() {
        return Texts.moving(TIP.get());
    }
}
