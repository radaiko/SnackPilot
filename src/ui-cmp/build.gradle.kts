// Single place for plugin versions: declaring them per-module makes sibling modules
// load duplicate plugin classloaders, which breaks Kotlin/Native's shared build service.
plugins {
    kotlin("multiplatform") version "2.5.0" apply false
    kotlin("plugin.serialization") version "2.5.0" apply false
    id("org.jetbrains.kotlin.plugin.compose") version "2.5.0" apply false
    id("org.jetbrains.compose") version "1.13.0" apply false
    id("com.android.application") version "9.5.0" apply false
    id("com.android.kotlin.multiplatform.library") version "9.5.0" apply false
}
