package net.minecraft.client.gui.components;

import net.minecraft.network.chat.Component;

public class Button {
    protected Button(int width, Component text) {
    }

    public static Builder builder(Component text, Runnable pressed) {
        return null;
    }

    public void setMessage(Component text) {
    }

    public static class Builder {
        public Builder tooltip(Tooltip tooltip) {
            return this;
        }

        public Button build() {
            return null;
        }
    }
}
