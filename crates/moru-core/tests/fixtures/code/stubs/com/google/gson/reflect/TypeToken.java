package com.google.gson.reflect;

import java.lang.reflect.Type;

public class TypeToken<T> {
    protected TypeToken() {
    }

    public static <T> TypeToken<T> get(Class<T> type) {
        return null;
    }

    public Type getType() {
        return null;
    }
}
