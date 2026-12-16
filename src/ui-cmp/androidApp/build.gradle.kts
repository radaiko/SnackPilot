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
// Opt-in test-only harness: `-PsyntheticReminderTest=true` compiles the synthetic trigger into
// the Rust bridge and exposes the hidden controls in a debug APK. Release and aggregate tasks
// ignore the property, so it can never turn on in a release build.
val debugBuildRequested = gradle.startParameter.taskNames.any { it.endsWith("Debug", ignoreCase = true) }
val syntheticReminderTest =
    providers.gradleProperty("syntheticReminderTest").orNull == "true" && debugBuildRequested

val buildBridgeSo by tasks.registering(Exec::class) {
    group = "build"
    description = "Cross-compile snackpilot-cmp-bridge into jniLibs for the emulator and ARM devices."
    val outDir = coreJniLibs
    inputs.property("syntheticReminderTest", syntheticReminderTest)
    outputs.dir(coreJniLibs)
    workingDir = project.file("../bridge")
    doFirst {
        outDir.mkdirs()
        if (syntheticReminderTest) environment("SNACKPILOT_SYNTHETIC_REMINDER", "1") else environment.remove("SNACKPILOT_SYNTHETIC_REMINDER")
        val sdk = System.getenv("ANDROID_HOME") ?: System.getenv("ANDROID_SDK_ROOT")
            ?: error("ANDROID_HOME is not set; the NDK is required to build the bridge for Android")
        if (System.getenv("ANDROID_NDK_HOME").isNullOrEmpty()) {
            val ndk = File(sdk, "ndk").listFiles()?.sortedBy { it.name }?.lastOrNull()
                ?: error("no NDK under $sdk/ndk; install one (sdkmanager \"ndk;30.0.16248370\")")
            environment("ANDROID_NDK_HOME", ndk.absolutePath)
        }
        println("buildBridgeSo: NDK=${environment["ANDROID_NDK_HOME"]} synthetic=$syntheticReminderTest")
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
        buildConfigField("boolean", "SYNTHETIC_REMINDER_TEST", syntheticReminderTest.toString())
    }

    buildTypes {
        getByName("release") {
            isMinifyEnabled = false
            buildConfigField("boolean", "SYNTHETIC_REMINDER_TEST", "false")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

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
