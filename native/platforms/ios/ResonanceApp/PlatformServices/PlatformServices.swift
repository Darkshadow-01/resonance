import Foundation
import Network
import Security
import Observation

/// PlatformServices: Keychain credential vault, background URLSession downloads,
/// and metered-network awareness (switches cellular to bandwidth-saver when opted in).
@Observable
final class PlatformServices {
    private(set) var isConnected = true
    private(set) var isConstrainedNetwork = false
    private let monitor = NWPathMonitor()

    func warmNetworkMonitor() async {
        monitor.pathUpdateHandler = { [weak self] path in
            Task { @MainActor in
                self?.isConnected = path.status == .satisfied
                self?.isConstrainedNetwork = path.isExpensive || path.isConstrained
            }
        }
        monitor.start(queue: DispatchQueue(label: "resonance.network", qos: .utility))
    }

    func saveToken(account: String, tokenData: Data) throws {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "com.darkshadow.resonance",
            kSecAttrAccount as String: account,
            kSecAttrAccessible as String: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly,
            kSecValueData as String: tokenData,
        ]
        SecItemDelete(query as CFDictionary)
        let status = SecItemAdd(query as CFDictionary, nil)
        guard status == errSecSuccess else {
            throw NSError(domain: NSOSStatusErrorDomain, code: Int(status))
        }
    }

    func readToken(account: String) -> Data? {
        let query: [String: Any] = [
            kSecClass as String: kSecClassGenericPassword,
            kSecAttrService as String: "com.darkshadow.resonance",
            kSecAttrAccount as String: account,
            kSecReturnData as String: true,
            kSecMatchLimit as String: kSecMatchLimitOne,
        ]
        var item: CFTypeRef?
        guard SecItemCopyMatching(query as CFDictionary, &item) == errSecSuccess else {
            return nil
        }
        return item as? Data
    }

    // TODO: Wire background URLSession delegate writing `.part` files into shared app container
    // for atomic verification & rename by `resonance-store` / `resonance-sync`.
}
