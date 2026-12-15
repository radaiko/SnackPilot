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
            ComposeHost()
                .ignoresSafeArea(.all)
        }
    }
}

/// The Compose screen ships as a Kotlin framework; SwiftUI mounts the controller it vends.
struct ComposeHost: UIViewControllerRepresentable {
    func makeUIViewController(context: Context) -> UIViewController {
        MainViewControllerKt.MainViewController()
    }

    func updateUIViewController(_ controller: UIViewController, context: Context) {}
}
