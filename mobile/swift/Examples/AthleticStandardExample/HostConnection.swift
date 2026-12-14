// Connecting to an ath-host. The Swift guide shows each `guide:` region.
//
// The client ID and callback are placeholders. Register your own with the host's
// sign-in provider (docs/developers/mobile/iphone/sign-in-to-a-host.mdx).

import AthleticStandard
import AthleticStandardHost
import AuthenticationServices
import Foundation

enum HostConnection {
    // guide: host-sign-in
    /// Sign in through the system browser, once. Later launches reuse the saved
    /// session from the Keychain.
    @MainActor
    static func signIn(hostURL: URL, clientID: String, redirectURI: URL, anchor: @escaping () -> ASPresentationAnchor)
        async throws -> HostClient
    {
        let configuration = HostSignInConfiguration(hostURL: hostURL, clientID: clientID, redirectURI: redirectURI)
        let signIn = HostSignIn(configuration: configuration, store: KeychainTokenStore(configuration: configuration))
        if try await !signIn.isSignedIn() {
            try await signIn.signIn(browser: SystemBrowser(anchor: anchor))
        }
        return signIn.client()
    }
    // end guide

    // guide: host-records
    /// Read the person's record on the host, and add a source to it.
    static func addSource(_ host: HostClient) async throws -> String {
        let athleteID: String
        if let first = try await host.athletes().first {
            athleteID = first.athleteID
        } else {
            athleteID = try await host.createAthlete(displayName: "Example athlete").athleteID
        }
        let count = try await host.records(athleteID: athleteID).count
        let source = SourceData(sourceType: .manual, dataWriter: "Example app", dataRoute: "manual_entry")
        // Keep `write` with the unsent edit. After a lost reply, send the same write
        // again: the host answers with the first result and writes nothing new.
        let write = try host.prepareRecordCreation(athleteID: athleteID, data: .source(source))
        let saved = try await host.send(write)
        return "\(count) records; saved \(saved.records.first?.recordID ?? "") at revision \(saved.databaseRevision)"
    }
    // end guide
}
