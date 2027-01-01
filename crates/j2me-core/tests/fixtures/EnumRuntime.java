public class EnumRuntime {
    enum Action {
        REST, CAST { public String toString() { return "spell"; } }, RECOVER
    }
    enum Other { REST }

    public static void main(String[] args) {
        System.out.println(Enum.valueOf(Action.class, "REST") == Action.REST);
        Action cast = Action.valueOf("CAST");
        System.out.println(cast.name());
        System.out.println(cast);
        System.out.println(cast.ordinal());
        System.out.println(cast.getDeclaringClass() == Action.class);
        System.out.println(cast.getClass().isEnum());
        System.out.println(Action.class.isEnum());
        System.out.println(String.class.getEnumConstants() == null);
        System.out.println(cast.compareTo(Action.RECOVER));
        System.out.println(((Comparable)cast).compareTo(Action.REST));
        System.out.println(cast.hashCode() == System.identityHashCode(cast));
        Action[] copy = Action.class.getEnumConstants();
        copy[1] = null;
        System.out.println(Action.values()[1] == cast);
        switch (cast) {
            case CAST: System.out.println("cast"); break;
            default: System.out.println("wrong");
        }
        try { Action.valueOf("cast"); } catch (IllegalArgumentException e) { System.out.println("case"); }
        try { Action.valueOf(null); } catch (NullPointerException e) { System.out.println("null"); }
        try { ((Comparable)cast).compareTo(Other.REST); } catch (ClassCastException e) { System.out.println("type"); }
    }
}
