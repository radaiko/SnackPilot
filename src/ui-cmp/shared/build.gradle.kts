import org.jetbrains.kotlin.gradle.plugin.mpp.KotlinNativeTarget

plugins {
    kotlin("multiplatform")
    kotlin("plugin.serialization")
    id("com.android.kotlin.multiplatform.library")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.compose")
}

// Which Rust bridge archive the Kotlin/Native framework links: the simulator build uses the debug
// archive; a device release build is started with -PsnackpilotRustProfile=release.
val rustProfile: String =
    if ((findProperty("snackpilotRustProfile") as String?) == "release") "release" else "debug"

kotlin {
    jvm("desktop")

    val appleTargets = listOf(iosSimulatorArm64(), iosArm64())
    appleTargets.forEach { target ->
        target.binaries.framework {
            baseName = "Shared"
            isStatic = true
            // The Rust bridge is linked into the framework statically; the archive only exists
            // after tools/devops/cmp-bindings.sh ios has cross-compiled it on macOS.
            // Kotlin's target name and Rust's triple differ; map explicitly.
            val rustTriple = when (target.targetName) {
                "iosSimulatorArm64" -> "aarch64-apple-ios-sim"
                else -> "aarch64-apple-ios"
            }
            val archive = rootProject.file("bridge/target-mac/$rustTriple/$rustProfile/libsnackpilot_cmp_bridge.a")
            if (archive.isFile) {
                // Name the archive itself: a bare -L/-l pair is silently dropped by some
                // Kotlin/Native framework links, which leaves the Rust symbols undefined.
                linkerOpts(archive.absolutePath)
            }
            linkerOpts("-framework", "Security", "-framework", "CoreFoundation")
        }
    }

    android {
        namespace = "dev.radaiko.gourmetclient.cmp"
        compileSdk {
            version = release(37) { minorApiLevel = 2 }
        }
        minSdk = 29
    }

    // The Apple side talks to the Rust core through its generated C header. Those files only
    // exist after tools/devops/cmp-bindings.sh has run on macOS (the core staticlib crosses
    // into the framework at link time), so their absence must not break a Linux checkout.
    val bridgeHeader = file("src/nativeInterop/cinterop/snackpilot_cmp_bridgeFFI.h")
    if (bridgeHeader.isFile) {
        (appleTargets.filterIsInstance<KotlinNativeTarget>()).forEach { target ->
            target.compilations.getByName("main").cinterops.create("bridgeffi") {
                defFile(project.file("src/nativeInterop/cinterop/bridge.def"))
                includeDirs(project.file("src/nativeInterop/cinterop"))
            }
        }
    }

    sourceSets {
        val commonMain by getting {
            dependencies {
                implementation(compose.runtime)
                implementation(compose.foundation)
                implementation(compose.material3)
                // §2 needs the Ionicons glyphs (restaurant / receipt / wallet / settings) in both
                // outline and filled variants. Compose's own icon artifact is the closest official
                // match and pulls no third-party code.
                implementation(compose.materialIconsExtended)
                implementation(compose.ui)
                implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.9.0")
                implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.10.2")
            }
        }
        val commonTest by getting {
            dependencies {
                implementation(kotlin("test"))
                implementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.10.2")
            }
        }
        val desktopMain by getting {
            kotlin.srcDir("../generated/uniffi")
            dependencies {
                // JNA is what UniFFI's JVM bindings use to reach the Rust library.
                implementation("net.java.dev.jna:jna:5.15.0")
            }
        }
        val androidMain by getting {
            kotlin.srcDir("../generated/uniffi")
            dependencies {
                implementation("net.java.dev.jna:jna:5.15.0@aar")
                // Location and geofencing are Play Services APIs in the shipping app too
                // (map projection in tools/devops/cmp-bindings.md; approved dependency).
                implementation("com.google.android.gms:play-services-location:21.3.0")
                // Periodic background reminder/menu checks and headless geofence handling.
                implementation("androidx.work:work-runtime-ktx:2.10.0")
            }
        }
        val desktopTest by getting {
            dependencies {
                implementation(compose.desktop.currentOs)
                implementation("org.jetbrains.compose.ui:ui-test:1.13.0")
            }
        }
    }
}

tasks.withType<Test>().configureEach {
    systemProperty("java.awt.headless", "true")
    // The dev sandbox mounts /tmp noexec, so Skiko must extract + dlopen from an executable
    // directory. Only override when it exists — a stale Linux path breaks a normal host.
    val sandboxTmp = file("/workspace/.tools/tmp")
    if (sandboxTmp.isDirectory) {
        systemProperty("java.io.tmpdir", sandboxTmp.absolutePath)
        systemProperty("skiko.library.path", File(sandboxTmp, "skiko").absolutePath)
    }
    // UniFFI Kotlin bindings load libsnackpilot_core through JNA's loadIndirect().
    // The bridge is the crate the shells link; its debug build lives next to this tree.
    val nativeDir = file("../bridge/target/debug").canonicalFile
    systemProperty("jna.library.path", nativeDir.absolutePath)
    testLogging { showStandardStreams = true }
}
