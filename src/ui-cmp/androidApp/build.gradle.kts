plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.compose")
}

// The Rust bridge has to be cross-compiled before the APK can hold it. `android_build_source`
// runs plain Gradle with no Rust step, so the step lives here — this is the one build-script
// change the port needs, and it only affects this new module.
// A plain java.io.File, not a Provider: AGP 9 rejects Provider instances in sourceSets.
val coreJniLibs = layout.projectDirectory.dir("build/coreJniLibs").asFile

val buildBridgeSo by tasks.registering(Exec::class) {
    group = "build"
    description = "Cross-compile snackpilot-cmp-bridge into jniLibs for the emulator and ARM devices."
    val outDir = coreJniLibs
    outputs.dir(coreJniLibs)
    workingDir = project.file("../bridge")
    doFirst {
        outDir.mkdirs()
        val sdk = System.getenv("ANDROID_HOME") ?: System.getenv("ANDROID_SDK_ROOT")
            ?: error("ANDROID_HOME is not set; the NDK is required to build the bridge for Android")
        if (System.getenv("ANDROID_NDK_HOME").isNullOrEmpty()) {
            val ndk = File(sdk, "ndk").listFiles()?.sortedBy { it.name }?.lastOrNull()
                ?: error("no NDK under $sdk/ndk; install one (sdkmanager \"ndk;30.0.16248370\")")
            environment("ANDROID_NDK_HOME", ndk.absolutePath)
        }
        println("buildBridgeSo: NDK=${environment["ANDROID_NDK_HOME"]}")
    }
    commandLine(
        "cargo", "ndk",
        "-t", "x86_64",
        "-t", "arm64-v8a",
        "-o", outDir.absolutePath,
        "--platform", "24",
        "build", "--locked",
    )
}

tasks.named("preBuild") { dependsOn(buildBridgeSo) }

android {
    namespace = "dev.radaiko.gourmetclient.cmp.app"
    compileSdk = 37
    compileSdkMinor = 2
    buildToolsVersion = "37.0.0"

    defaultConfig {
        // Interim id while the port lives beside the shipping app: the real
        // `dev.radaiko.gourmetclient` id is only taken over at the swap step, so both
        // can be installed on one device during validation.
        applicationId = "dev.radaiko.gourmetclient.cmp"
        minSdk = 24
        targetSdk = 37
        versionCode = 1
        versionName = "0.0.1-cmp.1"
    }

    buildTypes {
        getByName("release") { isMinifyEnabled = false }
    }

    buildFeatures { compose = true }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    sourceSets["main"].jniLibs.srcDir(coreJniLibs)
}

dependencies {
    implementation(project(":shared"))
    // :shared declares these as `implementation`, so an Android app must name them again.
    implementation("androidx.compose.foundation:foundation:1.13.0")
    implementation("androidx.compose.material3:material3:1.4.0")
    implementation("androidx.compose.ui:ui:1.13.0")
    implementation("androidx.activity:activity-compose:1.11.0")
    implementation("androidx.work:work-runtime-ktx:2.10.0")
}
