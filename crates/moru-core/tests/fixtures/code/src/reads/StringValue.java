package reads.molang.runtime.value;

/** A value of the language animations are written in. Everything a script can ask for is one. */
public class StringValue {
    final String value;

    public StringValue(String value) {
        this.value = value;
    }

    public String asString() {
        return value;
    }
}
