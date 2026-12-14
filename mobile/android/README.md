# Athletic Standard for Android apps

This folder holds the Android library `ai.athleticstandard:athleticstandard` and the
example app.

The guide for Android app developers is on the docs site. Start at
[Add the library](https://ath.fit/docs/developers/mobile/android/add-the-library). The
[phone library reference](https://ath.fit/docs/developers/api/phone) lists every type and
function. The pages are in
[`docs/developers/mobile/android/`](../../docs/developers/mobile/android/) in this
repository.

The library supports Android 7.0 (API 24) and later, on arm64-v8a phones and x86_64
emulators. It needs JDK 17 or later to build. Install it from Maven Central:

```kotlin
implementation("ai.athleticstandard:athleticstandard:3.2.1")
```

| Folder | What it holds |
|---|---|
| `athleticstandard/` | The library: its Gradle build, the hand-written Kotlin around the generated bindings (picked documents, app values on a record, error codes, and the host client), and its instrumented tests. |
| `example/` | The [example app](example/README.md). The guide's code samples come from it. |

The generated Kotlin and the native libraries are build output.
[`mobile/CONTRIBUTING.md`](../CONTRIBUTING.md) says how to build and test them.
