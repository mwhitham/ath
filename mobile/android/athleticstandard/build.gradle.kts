// The Android library: generated Kotlin bindings, the native library for each
// ABI, and hand-written platform code (D325, D331, D332).

plugins {
    id("com.android.library")
    `maven-publish`
}

group = "ai.athleticstandard"
version = providers.gradleProperty("athleticstandard.version").get()

// `debug` builds the Rust library faster for local test runs. Releases use `release`.
val rustProfile = providers.gradleProperty("athleticstandard.rustProfile").getOrElse("release")
val rustOutput = layout.buildDirectory.dir("rust/$rustProfile")
val repositoryRoot = rootDir.resolve("../..")
// The fixture bundle that mobile/tests/fixtures.rs writes (D333).
val fixtures = providers.gradleProperty("athleticstandard.fixtures")
    .getOrElse(repositoryRoot.resolve("target/mobile-fixtures").path)

android {
    namespace = "ai.athleticstandard"
    compileSdk = 36
    ndkVersion = "29.0.14206865"

    defaultConfig {
        minSdk = 24
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        consumerProguardFiles("consumer-rules.pro")
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets {
        getByName("main") {
            kotlin.directories.add(rustOutput.get().dir("kotlin").asFile.path)
            jniLibs.directories.add(rustOutput.get().dir("jniLibs").asFile.path)
        }
        getByName("androidTest") {
            assets.directories.add(fixtures)
        }
    }

    publishing {
        singleVariant("release") {
            withSourcesJar()
            withJavadocJar()
        }
    }
}

// Build the native library and generate the Kotlin bindings before anything
// reads them. The script checks 16 KB page alignment for each ABI.
val buildRust = tasks.register<Exec>("buildRust") {
    group = "build"
    description = "Builds libathleticstandard_mobile.so for each ABI and generates the Kotlin bindings."
    val output = rustOutput.get().asFile
    commandLine(repositoryRoot.resolve("mobile/scripts/build-android.sh").path, rustProfile, output.path)
    environment("ANDROID_NDK_HOME", androidComponents.sdkComponents.ndkDirectory.get().asFile.path)
    inputs.dir(repositoryRoot.resolve("core/src"))
    inputs.dir(repositoryRoot.resolve("mobile/src"))
    inputs.dir(repositoryRoot.resolve("src"))
    inputs.dir(repositoryRoot.resolve("skills"))
    inputs.file(repositoryRoot.resolve("Cargo.lock"))
    inputs.file(repositoryRoot.resolve("mobile/uniffi.toml"))
    inputs.file(repositoryRoot.resolve("core/uniffi.toml"))
    outputs.dir(output)
}

tasks.named("preBuild") { dependsOn(buildRust) }

dependencies {
    // UniFFI's Kotlin calls the native library through JNA. The `aar` build
    // carries JNA's own native code for each ABI. The POM declares it, so an
    // app resolves it with this library.
    api("net.java.dev.jna:jna:5.19.1@aar")
    implementation("androidx.annotation:annotation:1.9.1")
    // Custom Tabs for browser sign-in to a host (D330). Local use never opens it.
    implementation("androidx.browser:browser:1.9.0")

    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
}

publishing {
    publications {
        register<MavenPublication>("release") {
            groupId = "ai.athleticstandard"
            artifactId = "athleticstandard"
            afterEvaluate { from(components["release"]) }
            pom {
                name.set("Athletic Standard")
                description.set(
                    "Athletic Standard for Android apps: the record checks, calculations, and SQLite store of the Rust library.",
                )
                url.set("https://github.com/mwhitham/ath")
                licenses {
                    license {
                        name.set("MIT")
                        url.set("https://github.com/mwhitham/ath/blob/main/LICENSE")
                    }
                }
                developers {
                    developer {
                        id.set("mwhitham")
                        name.set("Athletic Standard contributors")
                        url.set("https://github.com/mwhitham")
                    }
                }
                scm {
                    url.set("https://github.com/mwhitham/ath")
                    connection.set("scm:git:https://github.com/mwhitham/ath.git")
                }
            }
        }
    }
    repositories {
        // A branch run publishes here and installs from here (D332).
        maven {
            name = "staging"
            url = uri(rootDir.resolve("build/repository"))
        }
    }
}
