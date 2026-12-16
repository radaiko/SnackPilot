package dev.radaiko.gourmetclient.cmp.ui

/**
 * Bridge between Compose's tab state and a native platform tab bar.
 *
 * Compose keeps ownership of the selected tab and its side effects; the native host only draws
 * the bar and forwards taps. The Swift host reads [selectedTab] and [tabBarVisible] and calls
 * [selectTab] when a native item is pressed.
 */
class NativeTabHost {
    var selectedTab: String = Tab.Menus.tag
    var tabBarVisible: Boolean = false
    internal var onSelect: ((String) -> Unit)? = null

    fun selectTab(tag: String) {
        onSelect?.invoke(tag)
    }

    internal fun sync(tag: String, visible: Boolean) {
        selectedTab = tag
        tabBarVisible = visible
    }
}
