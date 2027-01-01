# Athletic Standard for iPhone and Android apps

The Athletic Standard library runs inside iPhone and Android apps. It is the same Rust
library as the desktop `ath` program, so an app gets the same record checks, messages,
calculations, and file handling
([D325](../build-history/v3.1.0/decisions.md#d325-phones-get-the-library-through-uniffi-in-version-310)).

The guides for app developers are on the docs site:

- [What the phone library includes](https://ath.fit/docs/developers/mobile/what-the-phone-library-includes):
  what it does and leaves out, the phones it supports, and how an app gets data in.
- iPhone: start at [Add the package](https://ath.fit/docs/developers/mobile/iphone/add-the-package).
- Android: start at [Add the library](https://ath.fit/docs/developers/mobile/android/add-the-library).
- [Phone library reference](https://ath.fit/docs/developers/api/phone): every type and
  function, in Swift and Kotlin.

The pages are in [`docs/developers/mobile/`](../docs/developers/mobile/) in this
repository.

## Install

- **iPhone:** add the Swift package `https://github.com/mwhitham/ath` from version
  3.3.0, with the `AthleticStandard` library. Add `AthleticStandardHost` too if the app
  connects to a host.
- **Android:** `implementation("ai.athleticstandard:athleticstandard:3.3.0")`, from
  Maven Central.

Version 3.3.0 reads and writes record format 3.3.0, which adds the athlete's equipment,
training schedule, food needs, and food targets. The Android library was first
published at 3.2.1, a packaging fix; it was never published at 3.2.0.

## The example apps

Each guide's code samples come from an example app that is built and tested with the
library. `mobile/tests/guides.rs` checks that every sample on the guide pages is a marked
region of an example file, unchanged.

- iPhone: [swift/Examples/AthleticStandardExample](swift/Examples/AthleticStandardExample/README.md).
  `swift run AthleticStandardExample` runs it on a Mac.
- Android: [android/example](android/example/README.md). Open `mobile/android/example`
  in Android Studio.

Each example is a starting point: copy it, rename it, and change it.

## Work on the library

[CONTRIBUTING.md](CONTRIBUTING.md) says how to build, test, and release the library
itself. The library is under the MIT license ([LICENSE](../LICENSE)).
