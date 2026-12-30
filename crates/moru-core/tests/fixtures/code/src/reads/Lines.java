package reads;

import net.minecraft.ChatFormatting;
import net.minecraft.client.KeyMapping;
import net.minecraft.network.chat.Component;
import net.minecraft.world.entity.player.Player;
import net.minecraft.world.item.ItemStack;

/** Lines of the language file with something in them. */
public class Lines {
    static Component left(ItemStack item, int count) {
        return Component.translatable("reads.left", item.getHoverName().copy().withStyle(ChatFormatting.GREEN), count);
    }

    static Component press(KeyMapping key, Component action) {
        return Component.translatable("reads.press", key.getTranslatedKeyMessage(), action);
    }

    static Component sold(ItemStack item, Player player) {
        return Component.translatable("reads.sold", item.getHoverName(), player.getDisplayName());
    }

    static Component soldAll(ItemStack item, int count) {
        return Component.translatable("reads.sold", item.getHoverName(), count);
    }

    static Component title(Component name) {
        return Component.translatable("reads.title", name);
    }

    static Component hours(int count) {
        return Component.literal(count + " hour" + (count == 1 ? "" : "s"));
    }

    static Component nothing(boolean restores) {
        return Component.literal("Nothing to " + (restores ? "restore" : "delete"));
    }

    static Component hint() {
        return Component.literal(ChatFormatting.GREEN + "This card is new");
    }

    static Component formatted(ItemStack item, int count) {
        return Component.literal(String.format("%2$d of %1$s are left", item.getHoverName(), count));
    }

    static Component by(String name, Player player) {
        String who = player == null ? name : "nobody";
        return Component.literal("Made by " + who);
    }

    /** The name of each says what its short text is about. */
    enum Perk {
        SEALS("greed_seal_discount", "lower Seal costs"),
        SHIELD("magic_shield_reg", "Shield Regen");

        final String id;
        final Component text;

        Perk(String id, String text) {
            this.id = id;
            this.text = Component.literal(text);
        }
    }
}
