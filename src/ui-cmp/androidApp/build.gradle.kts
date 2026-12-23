import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.compose")
}

// The Rust bridge has to be cross-compiled before the APK can hold it. `android_build_source`
// runs plain Gradle with no Rust step, so the step lives here — this is the one build-script
// change the port needs, and it only affects this new module.
// A plain java.io.File, not a Provider: AGP 9 rejects Provider instances in sourceSets.
val bridgeJniRoot = layout.projectDirectory.dir("build/coreJniLibs").asFile
val debugJniLibs = File(bridgeJniRoot, "debug")
val releaseJniLibs = File(bridgeJniRoot, "release")
// Opt-in test-only harness: `-PsyntheticReminderTest=true` compiles the synthetic trigger into
// the Rust bridge and exposes the hidden controls in a debug APK. Release and aggregate tasks
// ignore the property, so it can never turn on in a release build.
val debugBuildRequested = gradle.startParameter.taskNames.any { it.endsWith("Debug", ignoreCase = true) }
val syntheticReminderTest =
    providers.gradleProperty("syntheticReminderTest").orNull == "true" && debugBuildRequested

fun registerBridgeBuild(name: String, outDir: File, release: Boolean, synthetic: Boolean): TaskProvider<Exec> =
    tasks.register<Exec>(name) {
        group = "build"
        description = "Cross-compile snackpilot-cmp-bridge into jniLibs (${if (release) "release" else "debug"})."
        inputs.property("syntheticReminderTest", synthetic)
        outputs.dir(outDir)
        workingDir = project.file("../bridge")
        doFirst {
            outDir.mkdirs()
            if (synthetic) environment("SNACKPILOT_SYNTHETIC_REMINDER", "1") else environment.remove("SNACKPILOT_SYNTHETIC_REMINDER")
            val sdk = System.getenv("ANDROID_HOME") ?: System.getenv("ANDROID_SDK_ROOT")
                ?: error("ANDROID_HOME is not set; the NDK is required to build the bridge for Android")
            if (System.getenv("ANDROID_NDK_HOME").isNullOrEmpty()) {
                val ndk = File(sdk, "ndk").listFiles()?.sortedBy { it.name }?.lastOrNull()
                    ?: error("no NDK under $sdk/ndk; install one (sdkmanager \"ndk;30.0.16248370\")")
                environment("ANDROID_NDK_HOME", ndk.absolutePath)
            }
            println("buildBridgeSo: profile=${if (release) "release" else "debug"} NDK=${environment["ANDROID_NDK_HOME"]} synthetic=$synthetic")
        }
        val cmd = mutableListOf(
            "cargo", "ndk",
            "-t", "x86_64",
            "-t", "arm64-v8a",
            "-o", outDir.absolutePath,
            "--platform", "29",
            "build", "--locked",
        )
        // The release AAB must carry the optimised Rust bridge, not the debug profile.
        if (release) cmd += "--release"
        commandLine(cmd)
    }

val buildBridgeDebug = registerBridgeBuild("buildBridgeDebug", debugJniLibs, release = false, synthetic = syntheticReminderTest)
val buildBridgeRelease = registerBridgeBuild("buildBridgeRelease", releaseJniLibs, release = true, synthetic = false)

// The variant pre-build tasks are created lazily by AGP, so match them instead of named().
tasks.matching { it.name == "preDebugBuild" }.configureEach { dependsOn(buildBridgeDebug) }
tasks.matching { it.name == "preReleaseBuild" }.configureEach { dependsOn(buildBridgeRelease) }

android {
    namespace = "dev.radaiko.gourmetclient.cmp.app"
    compileSdk = 37
    compileSdkMinor = 2
    buildToolsVersion = "37.0.0"

    defaultConfig {
        // The shipping id: the Compose app replaces the gpui app in place (same package and
        // signing identity), so v1/v2 credentials and storage under this id stay readable.
        applicationId = "dev.radaiko.gourmetclient"
        minSdk = 29          // shipped v1 floor
        targetSdk = 36       // what the gpui app shipped with
        versionCode = 48     // last shipped Play version was 47; the release bump goes above it
        versionName = "2.3.0"
        buildConfigField("boolean", "SYNTHETIC_REMINDER_TEST", syntheticReminderTest.toString())
    }

    // Release signing reads the gitignored keystore.properties (created by
    // `make android-keystore`), same mechanism as the gpui app. Without it the release build
    // stays unsigned so a plain assembleDebug keeps working.
    val keystoreProps = rootProject.file("keystore.properties")
    val keystore = if (keystoreProps.exists()) {
        Properties().apply { keystoreProps.inputStream().use { load(it) } }
    } else {
        null
    }
    signingConfigs {
        if (keystore != null) {
            create("release") {
                storeFile = rootProject.file(keystore.getProperty("storeFile"))
                storePassword = keystore.getProperty("storePassword")
                keyAlias = keystore.getProperty("keyAlias")
                keyPassword = keystore.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        debug {
            isDebuggable = true
        }
        getByName("release") {
            isMinifyEnabled = false
            signingConfig = signingConfigs.findByName("release")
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

    sourceSets["debug"].jniLibs.srcDir(debugJniLibs)
    sourceSets["release"].jniLibs.srcDir(releaseJniLibs)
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
