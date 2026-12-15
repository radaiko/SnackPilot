import Foundation
import Security
import UserNotifications

/// The port's iOS host services, registered into the Rust bridge before `bridge_start`
/// (`snackpilot_cmp_ios_register_host`). Mirrors the shipping shims:
///
/// - Keychain: generic-password items under service `app:no-auth`, byte-compatible with v1, so
///   an upgraded install keeps its saved login.
/// - Notifications: `UNUserNotificationCenter`; kind 0/1 add a request (immediate or after the
///   delay computed from `fireAtEpochMs`), kind 2 removes it. Channels are Android-only.
enum KeychainStore {
    private static let service = "app:no-auth"

    private static func query(for key: String) -> [String: Any] {
        [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: service,
            kSecAttrAccount as String: key,
        ]
    }

    static func set(key: String, value: String) -> Bool {
        let base = query(for: key)
        SecItemDelete(base as CFDictionary)
        var attributes = base
        attributes[kSecAttrGeneric as String] = Data(key.utf8)
        attributes[kSecValueData as String] = Data(value.utf8)
        attributes[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlock
        return SecItemAdd(attributes as CFDictionary, nil) == errSecSuccess
    }

    static func get(key: String) -> String? {
        var base = query(for: key)
        base[kSecReturnData as String] = true
        base[kSecMatchLimit as String] = kSecMatchLimitOne
        var result: AnyObject?
        guard SecItemCopyMatching(base as CFDictionary, &result) == errSecSuccess,
              let data = result as? Data else { return nil }
        return String(data: data, encoding: .utf8)
    }

    static func delete(key: String) -> Bool {
        let status = SecItemDelete(query(for: key) as CFDictionary)
        return status == errSecSuccess || status == errSecItemNotFound
    }
}

final class NotificationService: NSObject, UNUserNotificationCenterDelegate {
    static let shared = NotificationService()
    private let center = UNUserNotificationCenter.current()

    func configure() {
        center.delegate = self
    }

    func requestPermissionGranted() async -> Bool {
        (try? await center.requestAuthorization(options: [.alert, .sound, .badge])) ?? false
    }

    func currentGranted() -> Bool {
        var granted = false
        let sem = DispatchSemaphore(value: 0)
        center.getNotificationSettings { settings in
            granted = settings.authorizationStatus == .authorized
                || settings.authorizationStatus == .provisional
                || settings.authorizationStatus == .ephemeral
            sem.signal()
        }
        _ = sem.wait(timeout: .now() + 5)
        return granted
    }

    func execute(kind: Int32, id: String, title: String, body: String,
                 fireAtEpochMs: Int64, screen: String) {
        switch kind {
        case 0, 1:
            let nowMs = Date().timeIntervalSince1970 * 1000
            let delay: TimeInterval = kind == 1
                ? max(1, (Double(fireAtEpochMs) - nowMs) / 1000)
                : 0
            let content = UNMutableNotificationContent()
            content.title = title
            content.body = body
            content.sound = .default
            if !screen.isEmpty { content.userInfo = ["screen": screen] }
            let trigger: UNNotificationTrigger? = delay > 0
                ? UNTimeIntervalNotificationTrigger(timeInterval: delay, repeats: false)
                : nil
            center.add(UNNotificationRequest(identifier: id, content: content, trigger: trigger))
        case 2:
            center.removePendingNotificationRequests(withIdentifiers: [id])
            center.removeDeliveredNotifications(withIdentifiers: [id])
        default:
            break
        }
    }

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        completionHandler([.banner, .sound, .list])
    }
}

typealias KeychainGetFn = @convention(c) (UnsafePointer<CChar>, UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?) -> UInt8
typealias KeychainSetFn = @convention(c) (UnsafePointer<CChar>, UnsafePointer<CChar>) -> UInt8
typealias KeychainDeleteFn = @convention(c) (UnsafePointer<CChar>) -> UInt8
typealias NotifyFn = @convention(c) (Int32, UnsafePointer<CChar>, UnsafePointer<CChar>, UnsafePointer<CChar>, UnsafePointer<CChar>, Int64, UnsafePointer<CChar>) -> UInt8
typealias RequestPermissionFn = @convention(c) () -> UInt8

/// Layout must match `IosHostTable` in `bridge/src/lib.rs`: u32 size, then five function
/// pointers (4 bytes of padding after size on 64-bit).
struct IosHostTable {
    var size: UInt32
    var keychainGet: KeychainGetFn?
    var keychainSet: KeychainSetFn?
    var keychainDelete: KeychainDeleteFn?
    var notify: NotifyFn?
    var requestPermission: RequestPermissionFn?
}

private func cKeychainGet(_ keyPtr: UnsafePointer<CChar>,
                          _ out: UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?) -> UInt8 {
    guard let out = out else { return 2 }
    let key = String(cString: keyPtr)
    guard let value = KeychainStore.get(key: key) else { return 0 }
    out.pointee = strdup(value)
    return 1
}

private func cKeychainSet(_ keyPtr: UnsafePointer<CChar>,
                          _ valuePtr: UnsafePointer<CChar>) -> UInt8 {
    let key = String(cString: keyPtr)
    let value = String(cString: valuePtr)
    return KeychainStore.set(key: key, value: value) ? 1 : 0
}

private func cKeychainDelete(_ keyPtr: UnsafePointer<CChar>) -> UInt8 {
    return KeychainStore.delete(key: String(cString: keyPtr)) ? 1 : 0
}

private func cNotify(_ kind: Int32, _ idPtr: UnsafePointer<CChar>, _ titlePtr: UnsafePointer<CChar>,
                     _ bodyPtr: UnsafePointer<CChar>, _ channelPtr: UnsafePointer<CChar>,
                     _ fireAtEpochMs: Int64, _ screenPtr: UnsafePointer<CChar>) -> UInt8 {
    _ = String(cString: channelPtr) // Android-only
    NotificationService.shared.execute(
        kind: kind,
        id: String(cString: idPtr),
        title: String(cString: titlePtr),
        body: String(cString: bodyPtr),
        fireAtEpochMs: fireAtEpochMs,
        screen: String(cString: screenPtr)
    )
    return 1
}

private func cRequestPermission() -> UInt8 {
    let service = NotificationService.shared
    if Thread.isMainThread {
        Task { _ = await service.requestPermissionGranted() }
        return service.currentGranted() ? 1 : 0
    }
    let sem = DispatchSemaphore(value: 0)
    var granted = false
    Task {
        granted = await service.requestPermissionGranted()
        sem.signal()
    }
    _ = sem.wait(timeout: .now() + 60)
    return granted ? 1 : 0
}

@_silgen_name("snackpilot_cmp_ios_register_host")
private func snackpilot_cmp_ios_register_host(_ table: UnsafePointer<IosHostTable>) -> UInt8

enum IosHostBridge {
    /// Called once from `SnackPilotApp.init` before the Kotlin controller starts the bridge.
    static func register() {
        NotificationService.shared.configure()
        var table = IosHostTable(
            size: 6,
            keychainGet: cKeychainGet,
            keychainSet: cKeychainSet,
            keychainDelete: cKeychainDelete,
            notify: cNotify,
            requestPermission: cRequestPermission
        )
        let ok = snackpilot_cmp_ios_register_host(&table)
        if ok == 0 {
            NSLog("%@", "snackpilot_cmp_ios_register_host rejected the host table")
        }
    }
}
