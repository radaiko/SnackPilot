import SwiftUI
import Shared

@main
struct SnackPilotApp: App {
    init() {
        // Keychain + notification host services, before the Compose controller starts the bridge.
        IosHostBridge.register()
    }

    var body: some Scene {
        WindowGroup {
            ZStack(alignment: .bottom) {
                ComposeHost()
                    .ignoresSafeArea(.all)
                NativeTabBarOverlay(host: IosNativeTabBar.shared.host)
            }
        }
    }
}

/// The Compose screen ships as a Kotlin framework; SwiftUI mounts the controller it vends.
struct ComposeHost: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> UIViewController {
        #if DEBUG && SYNTHETIC_REMINDER_TEST
        MainViewControllerKt.MainViewController(syntheticReminderTest: true)
        #else
        MainViewControllerKt.MainViewController(syntheticReminderTest: false)
        #endif
    }

    func updateUIViewController(_ controller: UIViewController, context: Context) {}
}

/// Native iOS tab bar. iOS 26 and later use Liquid Glass; older systems use the native
/// system material. Compose keeps ownership of the selected tab and forwards taps through the
/// Kotlin host, so refresh and notification navigation stay in one place.
struct NativeTabBarOverlay: View {
    let host: NativeTabHost
    @State private var selected = "menus"
    @State private var visible = false

    private let tabs: [(tag: String, title: String, icon: String, activeIcon: String)] = [
        ("menus", "Menüs", "fork.knife", "fork.knife"),
        ("orders", "Bestellungen", "receipt", "receipt.fill"),
        ("billing", "Abrechnung", "wallet.pass", "wallet.pass.fill"),
        ("settings", "Einstellungen", "gearshape", "gearshape.fill"),
    ]

    var body: some View {
        Group {
            if visible {
                bar
                    .padding(.horizontal, 16)
                    .padding(.bottom, 8)
                    .transition(.opacity)
            }
        }
        .animation(.easeInOut(duration: 0.18), value: visible)
        .onReceive(
            Timer.publish(every: 0.1, on: .main, in: .common).autoconnect()
        ) { _ in
            if selected != host.selectedTab { selected = host.selectedTab }
            if visible != host.tabBarVisible { visible = host.tabBarVisible }
        }
    }

    @ViewBuilder
    private var bar: some View {
        if #available(iOS 26.0, *) {
            buttons
                .glassEffect(.regular.interactive(), in: Capsule())
                .shadow(color: .black.opacity(0.10), radius: 12, y: 4)
        } else {
            buttons
                .background(.ultraThinMaterial, in: Capsule())
                .overlay(Capsule().strokeBorder(.white.opacity(0.22), lineWidth: 0.5))
                .shadow(color: .black.opacity(0.12), radius: 12, y: 4)
        }
    }

    private var buttons: some View {
        HStack(spacing: 0) {
            ForEach(tabs, id: \.tag) { tab in
                let isSelected = selected == tab.tag
                Button {
                    selected = tab.tag
                    host.selectTab(tag: tab.tag)
                } label: {
                    VStack(spacing: 2) {
                        Image(systemName: isSelected ? tab.activeIcon : tab.icon)
                            .font(.system(size: 19, weight: .semibold))
                            .frame(height: 22)
                        Text(tab.title)
                            .font(.system(size: 10, weight: .semibold))
                            .lineLimit(1)
                            .minimumScaleFactor(0.7)
                    }
                    .frame(maxWidth: .infinity, minHeight: 48)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .foregroundStyle(isSelected ? Color.accentColor : Color.primary.opacity(0.72))
                .accessibilityIdentifier("tab-\(tab.tag)")
                .accessibilityLabel(tab.title)
                .accessibilityAddTraits(isSelected ? .isSelected : [])
            }
        }
        .padding(.horizontal, 6)
        .padding(.vertical, 4)
    }
}
