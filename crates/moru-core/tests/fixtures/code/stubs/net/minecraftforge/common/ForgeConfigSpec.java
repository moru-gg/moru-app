package net.minecraftforge.common;

public class ForgeConfigSpec {
    public static class Builder {
        public Builder comment(String text) {
            return this;
        }

        public Builder define(String path, int value) {
            return this;
        }

        public <T> ConfigValue<T> define(String path, T value) {
            return null;
        }
    }

    public static class ConfigValue<T> {
        public T get() {
            return null;
        }
    }
}
