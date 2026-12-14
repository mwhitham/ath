# Swift example

A small SwiftUI app that uses the Athletic Standard library. It is a starting point:
copy its files into a new app and change them. The
[iPhone guide](https://ath.fit/docs/developers/mobile/iphone/add-the-package) explains each
part, with the same code.

| File | What it does |
|---|---|
| `Records.swift` | Opens the athlete's file, migrates an older one, adds sources, readings, and workouts, reads, renames, and deletes records, and checks a form. |
| `Calculations.swift` | Runs `hrv-change` on one reading, and weekly means on the file and on records in memory. |
| `AppValues.swift` | Stores the app's own `Codable` value on a workout. |
| `Documents.swift` | Adds a reading to a file the person picked, and saves it back. |
| `HostConnection.swift` | Signs in to an `ath-host` and adds a source there. |
| `ExampleApp.swift` | The screen that runs them. |

`mobile/swift/Tests/AthleticStandardExampleTests` runs this code on every test run.

## Run it on a Mac

From the repository root:

```sh
mobile/scripts/build-apple.sh debug
swift run AthleticStandardExample
```

The first command builds the native library, which the package on `main` uses. An app
that adds a released version gets the prebuilt library instead.

## Start an iPhone app from it

1. In Xcode, create an iOS App project with SwiftUI.
2. Add the package `https://github.com/mwhitham/ath` by version, with the
   `AthleticStandard` library, and `AthleticStandardHost` if the app connects to a
   host.
3. Copy the Swift files from this folder into the app's target. In
   `ExampleApp.swift`, delete the `ExampleApp` struct, because the new project has its
   own `@main` app. Show `ContentView` from the app's own scene, or write your own
   screen.
4. Change the names that belong to the example:
   - the sources' `dataWriter`, `"Example app"`, to the app's name;
   - the extension key, `com.example.athlete/workout-feeling`, to a key of your own
     domain written backwards;
   - for a host, the client ID and callback address, to the ones you registered with
     the sign-in provider.
5. Replace the heart rate strap source with the app's real sources, one for each
   device, export, or form the app writes from.
