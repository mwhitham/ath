# Android example

A small Android app that uses the Athletic Standard library. It is a starting point:
copy it and change it. The
[Android guide](https://ath.fit/docs/developers/mobile/android/add-the-library) explains
each part, with the same code.

| File in `app/src/main/kotlin/ai/athleticstandard/example/` | What it does |
|---|---|
| `Records.kt` | Opens the athlete's file, migrates an older one, adds sources, readings, and workouts, reads, renames, and deletes records, and checks a form. |
| `Calculations.kt` | Runs `hrv-change` on one reading, and weekly means on the file and on records in memory. |
| `AppValues.kt` | Stores the app's own value on a workout, as JSON text. |
| `Documents.kt` | Adds a reading to a file the person picked, and saves it back. |
| `HostConnection.kt` | Signs in to an `ath-host` and adds a source there. |
| `MainActivity.kt` | The screen that runs them. |

The app installs the library by its coordinate, as any app does. It also runs the
library's own instrumented tests against that installed copy, with
`app/src/androidTest/.../ExampleTest.kt`, which runs this code.

## Run it

The example resolves the library from a local repository, so build the library first.
From `mobile/android`, with `ANDROID_HOME` and `JAVA_HOME` set:

```sh
./gradlew :athleticstandard:publishReleasePublicationToStagingRepository
./gradlew -p example :app:installDebug
```

Or open `mobile/android/example` in Android Studio after the first command.
`mobile/scripts/stage-android.sh` builds it, checks its release build, and runs its
tests on every connected device.

## Start an app from it

1. Copy this folder, and the Gradle wrapper from `mobile/android`, to a new
   repository.
2. In `settings.gradle.kts`, remove the `athleticstandard` repository: Maven Central
   has the library.
3. In `app/build.gradle.kts`:
   - name the version, such as
     `implementation("ai.athleticstandard:athleticstandard:3.2.1")`;
   - remove the `androidTest` source set lines that add the library's tests and
     fixtures, and the `instrumentedBuild` setting;
   - change `namespace`, `applicationId`, and `redirectScheme` to the app's own;
   - keep the ABI filter.
4. Move the Kotlin files to the app's package, and change the names that belong to the
   example:
   - the sources' `dataWriter`, `"Example app"`, to the app's name;
   - the extension key, `com.example.athlete/workout-feeling`, to a key of your own
     domain written backwards;
   - for a host, the client ID and callback address, to the ones you registered with
     the sign-in provider.
5. Replace the heart rate strap source with the app's real sources, one for each
   device, export, or form the app writes from.
