// Connecting to an ath-host. The Android guide shows each `guide:` region.
//
// The client ID and callback are placeholders. Register your own with the host's
// sign-in provider (docs/developers/mobile/android/sign-in-to-a-host.mdx).

package ai.athleticstandard.example

import ai.athleticstandard.core.RecordData
import ai.athleticstandard.core.SourceData
import ai.athleticstandard.core.SourceType
import ai.athleticstandard.host.CustomTabsBrowser
import ai.athleticstandard.host.HostClient
import ai.athleticstandard.host.HostSignIn
import ai.athleticstandard.host.HostSignInConfiguration
import ai.athleticstandard.host.KeystoreTokenStore
import android.app.Activity

object HostConnection {
    // guide: host-sign-in
    /**
     * Sign in through a Custom Tab, once. Later launches reuse the saved session.
     * Call it away from the main thread.
     */
    fun signIn(activity: Activity, hostUrl: String, clientId: String, redirectUri: String): HostClient {
        val configuration = HostSignInConfiguration(hostUrl, clientId, redirectUri)
        val signIn = HostSignIn(configuration, KeystoreTokenStore(activity))
        if (!signIn.isSignedIn()) signIn.signIn(CustomTabsBrowser(activity))
        return signIn.client()
    }
    // end guide

    // guide: host-records
    /** Read the person's record on the host, and add a source to it. */
    fun addSource(host: HostClient): String {
        val athleteId = host.athletes().firstOrNull()?.athleteId
            ?: host.createAthlete("Example athlete").athleteId
        val count = host.records(athleteId).size
        val source = SourceData(sourceType = SourceType.MANUAL, dataWriter = "Example app", dataRoute = "manual_entry")
        // Keep `write` with the unsent edit. After a lost reply, send the same write
        // again: the host answers with the first result and writes nothing new.
        val write = host.prepareRecordCreation(athleteId, RecordData.Source(source))
        val saved = host.send(write)
        return "$count records; saved ${saved.records.first().recordId} at revision ${saved.databaseRevision}"
    }
    // end guide
}
