# Rules an app's shrinker applies to this library.
# JNA finds its classes, and UniFFI's generated structures, by name at run time.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keep class ai.athleticstandard.** { *; }
-dontwarn java.awt.**
