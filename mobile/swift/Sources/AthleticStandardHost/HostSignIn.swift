import CryptoKit
import Foundation
import Security

#if canImport(AuthenticationServices)
    import AuthenticationServices
#endif

/// What an app registers with its sign-in provider, such as a WorkOS public OAuth
/// application (D330, https://ath.fit/docs/developers/host/sign-in-with-workos).
public struct HostSignInConfiguration: Sendable, Equatable {
    /// The host's address, such as `https://records.example.org`.
    public var hostURL: URL
    /// The app's registered public client ID.
    public var clientID: String
    /// The callback address registered for the app, such as
    /// `org.example.athlete:/oauth/callback`. It must match exactly.
    public var redirectURI: URL
    public var scopes: [String]
    /// Passed to the provider as `login_hint`, when the app knows the account.
    public var loginHint: String?

    public init(
        hostURL: URL, clientID: String, redirectURI: URL,
        scopes: [String] = ["openid", "profile", "email", "offline_access"], loginHint: String? = nil
    ) {
        self.hostURL = hostURL
        self.clientID = clientID
        self.redirectURI = redirectURI
        self.scopes = scopes
        self.loginHint = loginHint
    }
}

/// The tokens of one signed-in person for one host and app. Keep them in the
/// Keychain, never in an athlete file or export.
public struct HostTokens: Codable, Sendable, Equatable {
    public var accessToken: String
    public var refreshToken: String?
    public var expiresAt: Date
    public var tokenEndpoint: URL
    /// The host's resource identifier the tokens were issued for.
    public var resource: String
    public var clientID: String
}

/// Where `HostSignIn` keeps tokens.
public protocol HostTokenStore: Sendable {
    func load() throws -> HostTokens?
    func save(_ tokens: HostTokens) throws
    func clear() throws
}

/// Tokens in memory only, for tests and for apps that sign in each time.
public final class MemoryTokenStore: HostTokenStore, @unchecked Sendable {
    private var tokens: HostTokens?
    private let lock = NSLock()

    public init(_ tokens: HostTokens? = nil) {
        self.tokens = tokens
    }

    public func load() throws -> HostTokens? {
        lock.lock()
        defer { lock.unlock() }
        return tokens
    }

    public func save(_ tokens: HostTokens) throws {
        lock.lock()
        defer { lock.unlock() }
        self.tokens = tokens
    }

    public func clear() throws {
        lock.lock()
        defer { lock.unlock() }
        tokens = nil
    }
}

/// Tokens in the iOS or macOS Keychain, readable only on this device after it was
/// first unlocked.
public struct KeychainTokenStore: HostTokenStore {
    public let service: String
    public let account: String

    /// One entry per host and app.
    public init(configuration: HostSignInConfiguration, service: String = "ai.athleticstandard.host") {
        self.service = service
        account = configuration.hostURL.absoluteString + " " + configuration.clientID
    }

    private var query: [String: Any] {
        [kSecClass as String: kSecClassGenericPassword, kSecAttrService as String: service,
         kSecAttrAccount as String: account]
    }

    public func load() throws -> HostTokens? {
        var item: CFTypeRef?
        var search = query
        search[kSecReturnData as String] = true
        search[kSecMatchLimit as String] = kSecMatchLimitOne
        let status = SecItemCopyMatching(search as CFDictionary, &item)
        if status == errSecItemNotFound { return nil }
        guard status == errSecSuccess, let data = item as? Data else { throw HostSignInError.keychain(status) }
        return try JSONDecoder().decode(HostTokens.self, from: data)
    }

    public func save(_ tokens: HostTokens) throws {
        let data = try JSONEncoder().encode(tokens)
        let update = [kSecValueData as String: data]
        var status = SecItemUpdate(query as CFDictionary, update as CFDictionary)
        if status == errSecItemNotFound {
            var add = query
            add[kSecValueData as String] = data
            add[kSecAttrAccessible as String] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            status = SecItemAdd(add as CFDictionary, nil)
        }
        guard status == errSecSuccess else { throw HostSignInError.keychain(status) }
    }

    public func clear() throws {
        let status = SecItemDelete(query as CFDictionary)
        guard status == errSecSuccess || status == errSecItemNotFound else { throw HostSignInError.keychain(status) }
    }
}

/// Opens the provider's sign-in page in the system browser and returns the
/// callback address the provider redirected to.
public protocol AuthorizationBrowser: Sendable {
    func authorize(url: URL, callbackScheme: String) async throws -> URL
}

#if canImport(AuthenticationServices)
    /// The system browser through `ASWebAuthenticationSession` (RFC 8252). The app
    /// never sees the password.
    @MainActor
    public final class SystemBrowser: NSObject, AuthorizationBrowser, ASWebAuthenticationPresentationContextProviding
    {
        private let anchor: () -> ASPresentationAnchor
        private let ephemeral: Bool

        /// `anchor` returns the window that presents the sign-in sheet.
        /// `ephemeral` signs in without the browser's saved sessions.
        public init(ephemeral: Bool = false, anchor: @escaping () -> ASPresentationAnchor) {
            self.anchor = anchor
            self.ephemeral = ephemeral
        }

        public func authorize(url: URL, callbackScheme: String) async throws -> URL {
            try await withCheckedThrowingContinuation { continuation in
                let session = ASWebAuthenticationSession(url: url, callbackURLScheme: callbackScheme) { url, error in
                    if let url {
                        continuation.resume(returning: url)
                    } else if let error = error as? ASWebAuthenticationSessionError, error.code == .canceledLogin {
                        continuation.resume(throwing: HostSignInError.cancelled)
                    } else {
                        continuation.resume(throwing: error ?? HostSignInError.cancelled)
                    }
                }
                session.presentationContextProvider = self
                session.prefersEphemeralWebBrowserSession = ephemeral
                if !session.start() {
                    continuation.resume(throwing: HostSignInError.cancelled)
                }
            }
        }

        public nonisolated func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
            MainActor.assumeIsolated { anchor() }
        }
    }
#endif

/// Why sign-in did not finish.
public enum HostSignInError: Error, Sendable, Equatable {
    /// The person closed the sign-in page, or the provider answered `access_denied`.
    case cancelled
    /// The host names no sign-in provider, or its discovery document is unusable.
    case discoveryFailed(String)
    /// The callback is not the registered callback address.
    case callbackMismatch
    /// The callback belongs to another sign-in: its `state` is not the one sent.
    case stateMismatch
    /// The provider answered with an OAuth error.
    case providerError(code: String, description: String?)
    /// Nobody is signed in, or the provider no longer accepts the refresh token.
    case signInRequired
    case keychain(OSStatus)
}

/// Browser sign-in for `ath-host` with the authorization code flow and S256 PKCE
/// (RFC 8252, RFC 7636), and a token for the host's resource (RFC 8707) (D330).
///
/// `signIn(browser:)` reads the host's protected-resource metadata and the
/// provider's discovery document, opens the provider in the browser, checks that
/// the callback carries this sign-in's `state`, and exchanges the code.
/// `accessToken()` refreshes the token when it is about to expire. `client()`
/// makes a `HostClient` that uses it. Local files need none of this.
public actor HostSignIn {
    public let configuration: HostSignInConfiguration
    private let store: HostTokenStore
    private let session: URLSession
    /// A token this close to expiry is refreshed before it is sent.
    private let refreshMargin: TimeInterval
    private var refreshing: Task<HostTokens, Error>?

    public init(
        configuration: HostSignInConfiguration, store: HostTokenStore, session: URLSession = .shared,
        refreshMargin: TimeInterval = 60
    ) {
        self.configuration = configuration
        self.store = store
        self.session = session
        self.refreshMargin = refreshMargin
    }

    /// True when tokens are stored.
    public func isSignedIn() throws -> Bool {
        try store.load() != nil
    }

    /// A client for the host that signs each request with a current token.
    public nonisolated func client() -> HostClient {
        HostClient(baseURL: configuration.hostURL, accessToken: { try await self.accessToken() })
    }

    /// Sign in through `browser`. Replaces any stored tokens.
    public func signIn(browser: AuthorizationBrowser) async throws {
        let host = HostClient(baseURL: configuration.hostURL, token: "", session: session)
        let resource = try await host.protectedResource()
        guard let issuer = resource.authorizationServers.first, let issuerURL = URL(string: issuer) else {
            throw HostSignInError.discoveryFailed("the host names no sign-in provider")
        }
        let provider = try await discover(issuerURL)
        guard provider.issuer == issuer else {
            throw HostSignInError.discoveryFailed("the provider's issuer \(provider.issuer) is not \(issuer)")
        }
        let verifier = Self.randomURLSafe(bytes: 32)
        let state = Self.randomURLSafe(bytes: 16)
        guard var components = URLComponents(url: provider.authorizationEndpoint, resolvingAgainstBaseURL: false)
        else {
            throw HostSignInError.discoveryFailed("the authorization endpoint is not an address")
        }
        var items = components.queryItems ?? []
        items += [
            URLQueryItem(name: "response_type", value: "code"),
            URLQueryItem(name: "client_id", value: configuration.clientID),
            URLQueryItem(name: "redirect_uri", value: configuration.redirectURI.absoluteString),
            URLQueryItem(name: "scope", value: configuration.scopes.joined(separator: " ")),
            URLQueryItem(name: "state", value: state),
            URLQueryItem(name: "code_challenge", value: Self.challenge(for: verifier)),
            URLQueryItem(name: "code_challenge_method", value: "S256"),
            URLQueryItem(name: "resource", value: resource.resource),
        ]
        if let hint = configuration.loginHint { items.append(URLQueryItem(name: "login_hint", value: hint)) }
        components.queryItems = items
        guard let authorizationURL = components.url, let scheme = configuration.redirectURI.scheme else {
            throw HostSignInError.discoveryFailed("cannot build the sign-in address")
        }
        let callback = try await browser.authorize(url: authorizationURL, callbackScheme: scheme)
        let code = try Self.code(from: callback, redirectURI: configuration.redirectURI, state: state)
        let tokens = try await tokenRequest(
            provider.tokenEndpoint, resource: resource.resource,
            fields: [
                "grant_type": "authorization_code", "code": code,
                "redirect_uri": configuration.redirectURI.absoluteString, "client_id": configuration.clientID,
                "code_verifier": verifier, "resource": resource.resource,
            ], previousRefreshToken: nil)
        try store.save(tokens)
    }

    /// A current access token for the host, refreshed when it is about to expire.
    /// Throws `signInRequired` when nobody is signed in or the refresh is refused.
    public func accessToken() async throws -> String {
        guard let tokens = try store.load() else { throw HostSignInError.signInRequired }
        if tokens.expiresAt.timeIntervalSinceNow > refreshMargin {
            return tokens.accessToken
        }
        if let refreshing {
            return try await refreshing.value.accessToken
        }
        let task = Task { try await self.refresh(tokens) }
        refreshing = task
        defer { refreshing = nil }
        return try await task.value.accessToken
    }

    /// Forget the stored tokens. Local files are not touched.
    public func signOut() throws {
        try store.clear()
    }

    private func refresh(_ tokens: HostTokens) async throws -> HostTokens {
        guard let refreshToken = tokens.refreshToken else {
            try store.clear()
            throw HostSignInError.signInRequired
        }
        do {
            let fresh = try await tokenRequest(
                tokens.tokenEndpoint, resource: tokens.resource,
                fields: [
                    "grant_type": "refresh_token", "refresh_token": refreshToken, "client_id": tokens.clientID,
                    "resource": tokens.resource,
                ], previousRefreshToken: refreshToken)
            try store.save(fresh)
            return fresh
        } catch HostSignInError.providerError(code: "invalid_grant", _) {
            try store.clear()
            throw HostSignInError.signInRequired
        }
    }

    struct Provider: Decodable {
        let issuer: String
        let authorizationEndpoint: URL
        let tokenEndpoint: URL

        enum CodingKeys: String, CodingKey {
            case issuer
            case authorizationEndpoint = "authorization_endpoint"
            case tokenEndpoint = "token_endpoint"
        }
    }

    /// OpenID Connect discovery, then OAuth authorization server metadata.
    private func discover(_ issuer: URL) async throws -> Provider {
        for document in ["openid-configuration", "oauth-authorization-server"] {
            let url = issuer.appending(path: ".well-known").appending(path: document)
            var request = URLRequest(url: url)
            request.cachePolicy = .reloadIgnoringLocalCacheData
            guard let (data, response) = try? await session.data(for: request),
                (response as? HTTPURLResponse)?.statusCode == 200,
                let provider = try? JSONDecoder().decode(Provider.self, from: data)
            else { continue }
            return provider
        }
        throw HostSignInError.discoveryFailed("no discovery document at \(issuer.absoluteString)")
    }

    private func tokenRequest(
        _ endpoint: URL, resource: String, fields: [String: String], previousRefreshToken: String?
    ) async throws -> HostTokens {
        struct Reply: Decodable {
            let accessToken: String?
            let refreshToken: String?
            let expiresIn: Double?
            let error: String?
            let errorDescription: String?

            enum CodingKeys: String, CodingKey {
                case accessToken = "access_token"
                case refreshToken = "refresh_token"
                case expiresIn = "expires_in"
                case error
                case errorDescription = "error_description"
            }
        }
        var request = URLRequest(url: endpoint)
        request.httpMethod = "POST"
        request.cachePolicy = .reloadIgnoringLocalCacheData
        request.setValue("application/x-www-form-urlencoded", forHTTPHeaderField: "Content-Type")
        request.setValue("application/json", forHTTPHeaderField: "Accept")
        request.httpBody = Data(Self.form(fields).utf8)
        let (data, _) = try await session.data(for: request)
        let reply = try JSONDecoder().decode(Reply.self, from: data)
        if let error = reply.error {
            throw HostSignInError.providerError(code: error, description: reply.errorDescription)
        }
        guard let access = reply.accessToken else {
            throw HostSignInError.providerError(code: "invalid_response", description: "no access_token")
        }
        return HostTokens(
            accessToken: access, refreshToken: reply.refreshToken ?? previousRefreshToken,
            expiresAt: Date().addingTimeInterval(reply.expiresIn ?? 300), tokenEndpoint: endpoint,
            resource: resource, clientID: configuration.clientID)
    }

    /// The authorization code from a callback, after checking that the callback is
    /// the registered address and carries this sign-in's `state`.
    static func code(from callback: URL, redirectURI: URL, state: String) throws -> String {
        guard let received = URLComponents(url: callback, resolvingAgainstBaseURL: false),
            let expected = URLComponents(url: redirectURI, resolvingAgainstBaseURL: false),
            received.scheme?.lowercased() == expected.scheme?.lowercased(),
            (received.host ?? "") == (expected.host ?? ""), Self.samePath(received.path, expected.path)
        else { throw HostSignInError.callbackMismatch }
        let items = received.queryItems ?? []
        let value = { (name: String) in items.first(where: { $0.name == name })?.value }
        guard value("state") == state else { throw HostSignInError.stateMismatch }
        if let error = value("error") {
            if error == "access_denied" { throw HostSignInError.cancelled }
            throw HostSignInError.providerError(code: error, description: value("error_description"))
        }
        guard let code = value("code"), !code.isEmpty else {
            throw HostSignInError.providerError(code: "invalid_response", description: "the callback has no code")
        }
        return code
    }

    /// `/callback` and `/callback/` are one address; a provider may add the slash.
    private static func samePath(_ left: String, _ right: String) -> Bool {
        let trim = { (path: String) in path.hasSuffix("/") ? String(path.dropLast()) : path }
        return trim(left) == trim(right)
    }

    static func challenge(for verifier: String) -> String {
        base64URL(Data(SHA256.hash(data: Data(verifier.utf8))))
    }

    static func randomURLSafe(bytes count: Int) -> String {
        var bytes = [UInt8](repeating: 0, count: count)
        let status = SecRandomCopyBytes(kSecRandomDefault, count, &bytes)
        precondition(status == errSecSuccess, "the system random generator failed")
        return base64URL(Data(bytes))
    }

    static func base64URL(_ data: Data) -> String {
        data.base64EncodedString()
            .replacingOccurrences(of: "+", with: "-")
            .replacingOccurrences(of: "/", with: "_")
            .replacingOccurrences(of: "=", with: "")
    }

    static func form(_ fields: [String: String]) -> String {
        var allowed = CharacterSet.alphanumerics
        allowed.insert(charactersIn: "-._~")
        return fields.keys.sorted().map { key in
            let value = fields[key] ?? ""
            return
                "\(key.addingPercentEncoding(withAllowedCharacters: allowed) ?? key)=\(value.addingPercentEncoding(withAllowedCharacters: allowed) ?? value)"
        }.joined(separator: "&")
    }
}
