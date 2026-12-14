import org.jetbrains.kotlin.gradle.plugin.mpp.KotlinNativeTarget

plugins {
    kotlin("multiplatform")
    kotlin("plugin.serialization")
    id("com.android.kotlin.multiplatform.library")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.compose")
}

kotlin {
    jvm("desktop")

    val appleTargets = listOf(iosSimulatorArm64(), iosArm64())
    appleTargets.forEach { target ->
        target.binaries.framework {
            baseName = "Shared"
            isStatic = true
        }
    }

    android {
        namespace = "dev.radaiko.gourmetclient.cmp"
        compileSdk {
            version = release(37) { minorApiLevel = 2 }
        }
        minSdk = 24
    }

    // The Apple side talks to the Rust core through its generated C header. Those files only
    // exist after tools/devops/cmp-bindings.sh has run on macOS (the core staticlib crosses
    // into the framework at link time), so their absence must not break a Linux checkout.
    val coreHeader = file("src/nativeInterop/cinterop/snackpilot_coreFFI.h")
    if (coreHeader.isFile) {
        (appleTargets.filterIsInstance<KotlinNativeTarget>()).forEach { target ->
            target.compilations.getByName("main").cinterops.create("coreffi") {
                defFile(project.file("src/nativeInterop/cinterop/core.def"))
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
