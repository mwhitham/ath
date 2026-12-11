# Used only when the shrunk release build is the app under instrumented test.
# The test APK uses the app's copies of the Kotlin standard library and of
# androidx.tracing, so they are kept whole. The library needs no rule here: its
# consumer rules travel in its archive, and keeping them working is what this
# build checks.
-keep class kotlin.** { *; }
-keep class androidx.tracing.** { *; }
# The example test calls example code the app's screen does not use, such as
# Records.problems, so the example's own classes are kept whole too.
-keep class ai.athleticstandard.example.** { *; }
