plugins {
    id("com.android.application")
}

val athleticStandardVersion = providers.gradleProperty("athleticstandard.version").get()
val library = rootDir.resolve("../athleticstandard")
// The build type the instrumented tests run against: `debug`, or `release` to check
// the library inside a shrunk app.
val instrumentedBuild = providers.gradleProperty("example.testBuildType").getOrElse("debug")
// The fixture bundle that mobile/tests/fixtures.rs writes (D333).
val fixtures = providers.gradleProperty("athleticstandard.fixtures")
    .getOrElse(rootDir.resolve("../../../target/mobile-fixtures").path)

android {
    namespace = "ai.athleticstandard.example"
    compileSdk = 36

    defaultConfig {
        applicationId = "ai.athleticstandard.example"
        minSdk = 24
        targetSdk = 36
        versionCode = 1
        versionName = athleticStandardVersion
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        manifestPlaceholders["redirectScheme"] = "ai.athleticstandard.example"
        // guide: abi-filters
        // The library ships these two ABIs. JNA carries more, which the app leaves out.
        ndk { abiFilters += setOf("arm64-v8a", "x86_64") }
        // end guide
    }

    buildTypes {
        release {
            // An app's release build shrinks code; the library's consumer rules must
            // keep what JNA and the bindings find by name.
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            if (instrumentedBuild == "release") proguardFiles("instrumented-release-rules.pro")
            testProguardFiles("test-rules.pro")
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    testBuildType = instrumentedBuild

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        getByName("androidTest") {
            // The library's own instrumented tests, run against the installed copy.
            kotlin.directories.add(library.resolve("src/androidTest/kotlin").path)
            manifest.srcFile(library.resolve("src/androidTest/AndroidManifest.xml"))
            assets.directories.add(fixtures)
        }
    }

    packaging {
        // Native libraries stay uncompressed and page aligned in the APK.
        jniLibs.useLegacyPackaging = false
    }
}

dependencies {
    // An app names the version, such as "ai.athleticstandard:athleticstandard:3.1.0".
    implementation("ai.athleticstandard:athleticstandard:$athleticStandardVersion")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
}
