import SwiftUI
import Shared

@main
struct SnackPilotApp: App {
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
