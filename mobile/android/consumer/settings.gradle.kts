// An app that installs the Android library by its published coordinate (D332). It
// resolves `ai.athleticstandard:athleticstandard` from the staged repository that
// `mobile/scripts/stage-android.sh` writes, or from the repository named by
// `athleticstandard.repository`, and runs the library's instrumented tests against
// the installed copy. Its activity is the runnable Android example.
pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        maven {
            name = "athleticstandard"
            url = uri(providers.gradleProperty("athleticstandard.repository").getOrElse("../build/repository"))
        }
        google()
        mavenCentral()
    }
}

rootProject.name = "athleticstandard-consumer"
include(":app")
