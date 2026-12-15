import BackgroundTasks
import CoreLocation
import Foundation
import Security
import UIKit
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

    func userNotificationCenter(
        _ center: UNUserNotificationCenter,
        didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        // v1's `data.screen`: a tapped reminder opens the tab it is about.
        if let screen = response.notification.request.content.userInfo["screen"] as? String,
           !screen.isEmpty {
            screen.withCString { snackpilot_cmp_ios_set_pending_screen($0) }
        }
        completionHandler()
    }
}


/// CoreLocation wrapper for the single company geofence, ported from the shipping app's
/// `LocationService.swift` (notifications-location §2–§4). Region monitoring is device-only;
/// the simulator is used to verify the permission and one-shot fix paths.
final class LocationService: NSObject, CLLocationManagerDelegate {
    static let shared = LocationService()

    private let manager = CLLocationManager()
    private static let regionId = "company"
    private static let radiusM = 500.0

    var onRegionEvent: ((Bool) -> Void)?

    private var authWait: DispatchSemaphore?
    private var authResult: CLAuthorizationStatus?
    private var fixWait: DispatchSemaphore?
    private var fixResult: Result<CLLocation, Error>?
    private var pendingInitialStateRegionId: String?

    override init() {
        super.init()
        manager.delegate = self
        manager.desiredAccuracy = kCLLocationAccuracyBest
    }

    private func onMain<T>(_ work: @escaping () -> T) -> T {
        if Thread.isMainThread { return work() }
        return DispatchQueue.main.sync(execute: work)
    }

    var authorizedAlways: Bool {
        onMain { self.manager.authorizationStatus == .authorizedAlways }
    }

    func requestAlwaysAuthorization() -> CLAuthorizationStatus {
        let current: CLAuthorizationStatus = onMain { self.manager.authorizationStatus }
        guard current == .notDetermined else { return current }
        let sem = DispatchSemaphore(value: 0)
        authWait = sem
        onMain { self.manager.requestAlwaysAuthorization() }
        _ = sem.wait(timeout: .now() + 120)
        return authResult ?? current
    }

    func requestOneShotLocation() -> Result<CLLocation, Error> {
        let sem = DispatchSemaphore(value: 0)
        fixWait = sem
        onMain { self.manager.requestLocation() }
        guard sem.wait(timeout: .now() + 30) == .success else {
            return .failure(NSError(domain: "SnackPilot", code: 1,
                                    userInfo: [NSLocalizedDescriptionKey: "location timeout"]))
        }
        return fixResult ?? .failure(NSError(domain: "SnackPilot", code: 2,
                                             userInfo: [NSLocalizedDescriptionKey: "location unavailable"]))
    }

    var isMonitoringCompany: Bool {
        onMain { self.manager.monitoredRegions.contains { $0.identifier == Self.regionId } }
    }

    func startMonitoring(latitude: Double, longitude: Double, requestInitialState: Bool) -> Bool {
        onMain {
            guard CLLocationManager.isMonitoringAvailable(for: CLCircularRegion.self),
                  self.manager.authorizationStatus == .authorizedAlways else { return false }
            if self.isMonitoringCompany { return true }
            let region = CLCircularRegion(
                center: CLLocationCoordinate2D(latitude: latitude, longitude: longitude),
                radius: Self.radiusM, identifier: Self.regionId)
            region.notifyOnEntry = true
            region.notifyOnExit = true
            self.manager.startMonitoring(for: region)
            if requestInitialState {
                self.pendingInitialStateRegionId = Self.regionId
                self.manager.requestState(for: region)
            }
            return self.isMonitoringCompany
        }
    }

    func stopMonitoring() {
        onMain {
            for region in self.manager.monitoredRegions where region.identifier == Self.regionId {
                self.manager.stopMonitoring(for: region)
            }
        }
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        authResult = manager.authorizationStatus
        authWait?.signal()
        authWait = nil
    }

    func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        guard let loc = locations.last else { return }
        fixResult = .success(loc)
        fixWait?.signal()
        fixWait = nil
    }

    func locationManager(_ manager: CLLocationManager, didFailWithError error: Error) {
        fixResult = .failure(error)
        fixWait?.signal()
        fixWait = nil
    }

    func locationManager(_ manager: CLLocationManager, didDetermineState state: CLRegionState,
                         for region: CLRegion) {
        guard pendingInitialStateRegionId == region.identifier else { return }
        pendingInitialStateRegionId = nil
        if state == .inside { onRegionEvent?(true) }
    }

    func locationManager(_ manager: CLLocationManager, didEnterRegion region: CLRegion) {
        guard region.identifier == Self.regionId else { return }
        onRegionEvent?(true)
    }

    func locationManager(_ manager: CLLocationManager, didExitRegion region: CLRegion) {
        guard region.identifier == Self.regionId else { return }
        onRegionEvent?(false)
    }
}


/// The OS background half of the notification pipeline, ported from the shipping
/// `BackgroundSync.swift`: one app-refresh task that re-evaluates reminders from cached orders
/// and runs the new-menu check while the app is closed.
enum BackgroundSync {
    static let refreshId = "dev.radaiko.gourmetclient.sync"

    static func register() {
        BGTaskScheduler.shared.register(forTaskWithIdentifier: refreshId, using: nil) { task in
            handle(task)
        }
    }

    static func schedule() {
        let request = BGAppRefreshTaskRequest(identifier: refreshId)
        request.earliestBeginDate = Date(timeIntervalSinceNow: 15 * 60)
        do {
            try BGTaskScheduler.shared.submit(request)
        } catch {
            NSLog("background sync: submit failed: %@", String(describing: error))
        }
    }

    private static func handle(_ task: BGTask) {
        schedule()
        let finished = NSLock()
        var didFinish = false
        func finish(_ success: Bool) {
            finished.lock()
            defer { finished.unlock() }
            if didFinish { return }
            didFinish = true
            task.setTaskCompleted(success: success)
        }
        task.expirationHandler = { finish(false) }
        DispatchQueue.global(qos: .utility).async {
            snackpilot_cmp_ios_run_background_tick()
            finish(true)
        }
    }
}

typealias KeychainGetFn = @convention(c) (UnsafePointer<CChar>, UnsafeMutablePointer<UnsafeMutablePointer<CChar>?>?) -> UInt8
typealias KeychainSetFn = @convention(c) (UnsafePointer<CChar>, UnsafePointer<CChar>) -> UInt8
typealias KeychainDeleteFn = @convention(c) (UnsafePointer<CChar>) -> UInt8
typealias NotifyFn = @convention(c) (Int32, UnsafePointer<CChar>, UnsafePointer<CChar>, UnsafePointer<CChar>, UnsafePointer<CChar>, Int64, UnsafePointer<CChar>) -> UInt8
typealias RequestPermissionFn = @convention(c) () -> UInt8
typealias LocationAuthorisationFn = @convention(c) () -> UInt8
typealias LocationCurrentFn = @convention(c) (UnsafeMutablePointer<Double>, UnsafeMutablePointer<Double>) -> UInt8
typealias GeofenceStartFn = @convention(c) (Double, Double, UInt8) -> UInt8
typealias GeofenceStopFn = @convention(c) () -> UInt8
typealias GeofenceIsMonitoringFn = @convention(c) () -> UInt8
typealias BackgroundSyncFn = @convention(c) () -> UInt8
typealias OpenEmailFn = @convention(c) (UnsafePointer<CChar>, UnsafePointer<CChar>, UnsafePointer<CChar>) -> UInt8
typealias OpenAppSettingsFn = @convention(c) () -> UInt8
typealias TrackFn = @convention(c) (UnsafePointer<CChar>, UnsafePointer<CChar>) -> UInt8

/// Layout must match `IosHostTable` in `bridge/src/lib.rs`: u32 size, then thirteen function
/// pointers (4 bytes of padding after size on 64-bit).
struct IosHostTable {
    var size: UInt32
    var keychainGet: KeychainGetFn?
    var keychainSet: KeychainSetFn?
    var keychainDelete: KeychainDeleteFn?
    var notify: NotifyFn?
    var requestPermission: RequestPermissionFn?
    var locationAuthorisation: LocationAuthorisationFn?
    var locationCurrent: LocationCurrentFn?
    var geofenceStart: GeofenceStartFn?
    var geofenceStop: GeofenceStopFn?
    var geofenceIsMonitoring: GeofenceIsMonitoringFn?
    var backgroundSync: BackgroundSyncFn?
    var openEmail: OpenEmailFn?
    var openAppSettings: OpenAppSettingsFn?
    var track: TrackFn?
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

// All location callbacks are invoked from a Rust worker thread; touching CoreLocation or
// the main queue from the main thread here would deadlock the permission dialog.
private func cLocationAuthorisation() -> UInt8 {
    if Thread.isMainThread { return LocationService.shared.authorizedAlways ? 1 : 0 }
    let status = LocationService.shared.requestAlwaysAuthorization()
    return status == .authorizedAlways ? 1 : 0
}

private func cLocationCurrent(_ latitude: UnsafeMutablePointer<Double>,
                              _ longitude: UnsafeMutablePointer<Double>) -> UInt8 {
    if Thread.isMainThread { return 2 }
    switch LocationService.shared.requestOneShotLocation() {
    case .success(let fix):
        latitude.pointee = fix.coordinate.latitude
        longitude.pointee = fix.coordinate.longitude
        return 1
    case .failure:
        return 2
    }
}

private func cGeofenceStart(_ latitude: Double, _ longitude: Double, _ triggerOnEntry: UInt8) -> UInt8 {
    if Thread.isMainThread { return 0 }
    let armed = LocationService.shared.startMonitoring(
        latitude: latitude, longitude: longitude, requestInitialState: triggerOnEntry != 0)
    return armed ? 1 : 0
}

private func cGeofenceStop() -> UInt8 {
    if Thread.isMainThread { return 0 }
    LocationService.shared.stopMonitoring()
    return 1
}

private func cGeofenceIsMonitoring() -> UInt8 {
    return LocationService.shared.isMonitoringCompany ? 1 : 0
}

@_silgen_name("snackpilot_cmp_ios_on_geofence_event")
private func snackpilot_cmp_ios_on_geofence_event(_ inside: UInt8)

private func cBackgroundSync() -> UInt8 {
    BackgroundSync.schedule()
    return 1
}

private func cOpenEmail(_ toPtr: UnsafePointer<CChar>, _ subjectPtr: UnsafePointer<CChar>,
                        _ bodyPtr: UnsafePointer<CChar>) -> UInt8 {
    let recipient = String(cString: toPtr)
    guard !recipient.isEmpty else { return 0 }
    var components = URLComponents()
    components.scheme = "mailto"
    components.path = recipient
    var items: [URLQueryItem] = []
    let subject = String(cString: subjectPtr)
    if !subject.isEmpty { items.append(URLQueryItem(name: "subject", value: subject)) }
    let body = String(cString: bodyPtr)
    if !body.isEmpty { items.append(URLQueryItem(name: "body", value: body)) }
    if !items.isEmpty { components.queryItems = items }
    guard let url = components.url else { return 0 }
    DispatchQueue.main.async { UIApplication.shared.open(url) }
    return 1
}

private func cOpenAppSettings() -> UInt8 {
    guard let url = URL(string: UIApplication.openSettingsURLString) else { return 0 }
    DispatchQueue.main.async { UIApplication.shared.open(url) }
    return 1
}

/// Anonymous Aptabase event, same app key and self-hosted endpoint as the shipping app; the key
/// ships in the binary and is not a secret. Strictly fire-and-forget on a background session.
private let analyticsSessionId: String = {
    let epochSeconds = Int(Date().timeIntervalSince1970)
    let random = Int.random(in: 0...99_999_999)
    return String(format: "%d%08d", epochSeconds, random)
}()

private func cTrack(_ eventPtr: UnsafePointer<CChar>, _ propsPtr: UnsafePointer<CChar>) -> UInt8 {
    let event = String(cString: eventPtr)
    guard !event.isEmpty else { return 0 }
    let propsJson = String(cString: propsPtr)
    let props = (try? JSONSerialization.jsonObject(with: Data(propsJson.utf8))) as? [String: Any] ?? [:]
    let info = Bundle.main.infoDictionary
    let version = (info?["CFBundleShortVersionString"] as? String) ?? "0"
    let systemProps: [String: Any] = [
        "locale": Locale.current.identifier,
        "osName": "iOS",
        "osVersion": UIDevice.current.systemVersion,
        "deviceModel": UIDevice.current.model,
        "isDebug": false,
        "appVersion": version,
        "sdkVersion": "snackpilot-cmp@1.0.0",
    ]
    let formatter = ISO8601DateFormatter()
    formatter.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    let payload: [String: Any] = [
        "timestamp": formatter.string(from: Date()),
        "sessionId": analyticsSessionId,
        "eventName": event,
        "systemProps": systemProps,
        "props": props,
    ]
    guard let body = try? JSONSerialization.data(withJSONObject: [payload]),
          let url = URL(string: "https://hetzner-server-1.ibex-dory.ts.net/api/v0/events") else {
        return 1
    }
    var request = URLRequest(url: url)
    request.httpMethod = "POST"
    request.timeoutInterval = 5
    request.setValue("application/json", forHTTPHeaderField: "Content-Type")
    request.setValue("A-SH-1116712922", forHTTPHeaderField: "App-Key")
    request.httpBody = body
    URLSession.shared.dataTask(with: request) { _, _, _ in }.resume()
    return 1
}

@_silgen_name("snackpilot_cmp_ios_set_pending_screen")
private func snackpilot_cmp_ios_set_pending_screen(_ screen: UnsafePointer<CChar>?)

@_silgen_name("snackpilot_cmp_ios_run_background_tick")
private func snackpilot_cmp_ios_run_background_tick()

@_silgen_name("snackpilot_cmp_ios_register_host")
private func snackpilot_cmp_ios_register_host(_ table: UnsafePointer<IosHostTable>) -> UInt8

enum IosHostBridge {
    /// Called once from `SnackPilotApp.init` before the Kotlin controller starts the bridge.
    static func register() {
        NotificationService.shared.configure()
        BackgroundSync.register()
        LocationService.shared.onRegionEvent = { inside in
            snackpilot_cmp_ios_on_geofence_event(inside ? 1 : 0)
        }
        var table = IosHostTable(
            size: 15,
            keychainGet: cKeychainGet,
            keychainSet: cKeychainSet,
            keychainDelete: cKeychainDelete,
            notify: cNotify,
            requestPermission: cRequestPermission,
            locationAuthorisation: cLocationAuthorisation,
            locationCurrent: cLocationCurrent,
            geofenceStart: cGeofenceStart,
            geofenceStop: cGeofenceStop,
            geofenceIsMonitoring: cGeofenceIsMonitoring,
            backgroundSync: cBackgroundSync,
            openEmail: cOpenEmail,
            openAppSettings: cOpenAppSettings,
            track: cTrack
        )
        let ok = snackpilot_cmp_ios_register_host(&table)
        if ok == 0 {
            NSLog("%@", "snackpilot_cmp_ios_register_host rejected the host table")
        }
    }
}
