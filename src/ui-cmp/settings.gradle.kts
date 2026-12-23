// Compose Multiplatform port of the SnackPilot UI. Sits beside the shipping gpui tree
// (`src/ui`) until the last step, so `make check` and the app build stay untouched.
pluginManagement {
    repositories {
        google()
        gradlePluginPortal()
        mavenCentral()
    }
}

dependencyResolutionManagement {
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "snackpilot-cmp"

// The Android modules need a real SDK; the Apple/JVM side must still configure on a host
// without one (the dev sandbox, CI runners that only build iOS).
val androidSdkDir: String? = sequenceOf(
    file("local.properties").takeIf { it.isFile }?.readText()?.lineSequence()
        ?.firstOrNull { it.startsWith("sdk.dir=") }?.substringAfter("sdk.dir=")?.trim(),
    System.getenv("ANDROID_HOME"),
    System.getenv("ANDROID_SDK_ROOT"),
).filterNotNull().firstOrNull()?.takeIf { File(it).isDirectory }

include(":shared")
if (androidSdkDir != null && file("androidApp").isDirectory &&
    File(androidSdkDir, "platforms").listFiles()?.any { it.name.startsWith("android-37") } == true
) {
    include(":androidApp")
} else {
    logger.lifecycle("snackpilot-cmp: no Android SDK found — configuring without :androidApp")
}
