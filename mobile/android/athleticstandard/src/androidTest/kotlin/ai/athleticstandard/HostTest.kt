package ai.athleticstandard

import ai.athleticstandard.core.RecordData
import ai.athleticstandard.core.RecordType
import ai.athleticstandard.core.SourceData
import ai.athleticstandard.core.SourceType
import ai.athleticstandard.host.AuthorizationBrowser
import ai.athleticstandard.host.HostClient
import ai.athleticstandard.host.HostException
import ai.athleticstandard.host.HostSignIn
import ai.athleticstandard.host.HostSignInConfiguration
import ai.athleticstandard.host.HostSignInException
import ai.athleticstandard.host.HostTokenStore
import ai.athleticstandard.host.KeystoreTokenStore
import ai.athleticstandard.host.MemoryTokenStore
import ai.athleticstandard.host.PreparedWrite
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import java.net.HttpURLConnection
import java.net.URL
import java.util.UUID

/**
 * The host client and browser sign-in against a real `ath-host` and the test sign-in
 * provider that `mobile/scripts/host-test-env.sh` starts on the computer (D330). The
 * test script forwards both ports with `adb reverse` and passes their addresses as
 * the `hostUrl` and `issuer` arguments. The browser is a stand-in that loads the
 * sign-in page without following its redirect; the Custom Tab itself needs a person,
 * so it runs in the live provider check.
 */
@RunWith(AndroidJUnit4::class)
class HostTest {
    private val arguments = InstrumentationRegistry.getArguments()
    private val hostUrl: String = arguments.getString("hostUrl")
        ?: error("pass -Pandroid.testInstrumentationRunnerArguments.hostUrl (mobile/scripts/test-android.sh does)")
    private val issuer: String = arguments.getString("issuer") ?: error("pass the issuer argument")
    private val redirect = "ai.athleticstandard.test:/callback"
    private val source = """{"source_type":"wearable","data_writer":"Example Band","data_route":"provider_export"}"""

    private class TestBrowser(private val rewrite: (String) -> String = { it }) : AuthorizationBrowser {
        override fun authorize(url: String, redirectUri: String): String {
            val connection = URL(url).openConnection() as HttpURLConnection
            connection.instanceFollowRedirects = false
            try {
                assertEquals(302, connection.responseCode)
                return rewrite(connection.getHeaderField("Location"))
            } finally {
                connection.disconnect()
            }
        }
    }

    private fun signIn(client: String, person: String, store: HostTokenStore = MemoryTokenStore()): HostSignIn {
        val signIn = HostSignIn(HostSignInConfiguration(hostUrl, client, redirect, loginHint = person), store)
        signIn.signIn(TestBrowser())
        return signIn
    }

    private fun code(body: () -> Unit): String? = try {
        body()
        null
    } catch (error: HostException) {
        error.code
    }

    @Test
    fun signInWriteRetryAndStaleCorrection() {
        val client = signIn("athlete-app", "owner-${UUID.randomUUID()}").client()
        assertTrue(client.capabilities().operatorDisclosure.isNotEmpty())
        assertEquals("athlete-app", client.me().clientId)
        val athlete = client.createAthlete("Synthetic athlete")
        assertTrue(client.athletes().any { it.athleteId == athlete.athleteId })

        val write = client.prepareRecordCreation(athlete.athleteId, "source", source.toByteArray())
        val first = client.send(write)
        // Sent again after a lost reply, from the stored form: written once.
        assertEquals(first, client.send(PreparedWrite.fromJson(write.toJson())))
        val sourceId = first.records.first().recordId

        val corrected = source.replace("Example Band", "Example Band 2").toByteArray()
        assertEquals(2L, client.send(client.prepareCorrection(athlete.athleteId, sourceId, 1, corrected)).records.first().revision)
        assertEquals("stale", code { client.send(client.prepareCorrection(athlete.athleteId, sourceId, 1, corrected)) })
        assertEquals("request_conflict", code { client.send(write.copy(body = corrected)) })

        val records = JSONObject(client.recordsJson(athlete.athleteId).decodeToString()).getJSONArray("records")
        assertEquals(1, records.length())
        // The host's list feeds a memory snapshot directly.
        val builder = RecordSnapshotBuilder()
        builder.addRecordsJson(client.recordsJson(athlete.athleteId))
        assertEquals(1uL, builder.finish().recordCount())

        // The same reads and writes with the generated record types.
        val current = client.records(athlete.athleteId).single()
        assertEquals(sourceId, current.recordId)
        val sourceData = (current.data as RecordData.Source).v1
        assertEquals("Example Band 2", sourceData.dataWriter)
        val typed = client.prepareCorrection(
            athlete.athleteId,
            current,
            RecordData.Source(sourceData.copy(dataWriter = "Example Band 3")),
        )
        assertEquals(3L, client.send(typed).records.first().revision)
        val history = client.record(athlete.athleteId, sourceId)
        assertEquals(3uL, history.record.currentRevision)
        assertEquals(listOf(1uL, 2uL, 3uL), history.revisions.map { it.revision })
        val manual = RecordData.Source(SourceData(SourceType.MANUAL, "Example app", "manual_entry"))
        val added = client.send(client.prepareRecordCreation(athlete.athleteId, manual)).records.first().recordId
        assertEquals(
            listOf(sourceId, added),
            client.records(athlete.athleteId, RecordType.SOURCE).map { it.recordId },
        )
        assertEquals(4, client.changes(athlete.athleteId, 0).changes.size)
        val zip = client.export(athlete.athleteId)
        assertEquals(0x50, zip[0].toInt())
        assertEquals(0x4b, zip[1].toInt())
    }

    @Test
    fun anExpiredTokenIsRefreshedAndARefusedRefreshAsksForSignIn() {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        val store = KeystoreTokenStore(context, "test-${UUID.randomUUID()}")
        val person = "refresh-${UUID.randomUUID()}"
        val signIn = signIn("athlete-app", person, store)
        val tokens = store.load()!!
        store.save(tokens.copy(expiresAtMillis = System.currentTimeMillis() - 10_000))
        signIn.client().me()
        val refreshed = store.load()!!
        assertNotNull(refreshed.refreshToken)
        assertNotEquals(tokens.refreshToken, refreshed.refreshToken)
        assertTrue(refreshed.expiresAtMillis > System.currentTimeMillis())

        // The provider ends the person's sessions: the next refresh is refused.
        // Only this person's, so a test on another device keeps its own.
        val revoke = URL("$issuer/test/revoke-refresh-tokens?subject=$person").openConnection() as HttpURLConnection
        revoke.requestMethod = "POST"
        assertEquals(204, revoke.responseCode)
        store.save(refreshed.copy(expiresAtMillis = System.currentTimeMillis() - 10_000))
        try {
            signIn.accessToken()
            fail("a refused refresh gave a token")
        } catch (expected: HostSignInException.SignInRequired) {
        }
        assertFalse(signIn.isSignedIn())
    }

    @Test
    fun aCancelledOrForeignCallbackIsRefused() {
        val configuration = { hint: String -> HostSignInConfiguration(hostUrl, "athlete-app", redirect, loginHint = hint) }
        try {
            HostSignIn(configuration("cancel"), MemoryTokenStore()).signIn(TestBrowser())
            fail("a cancelled sign-in finished")
        } catch (expected: HostSignInException.Cancelled) {
        }
        val foreign = HostSignIn(configuration("person-1"), MemoryTokenStore())
        try {
            foreign.signIn(TestBrowser { it.replace("state=", "state=x") })
            fail("a callback with another state was accepted")
        } catch (expected: HostSignInException.StateMismatch) {
        }
        try {
            foreign.signIn(TestBrowser { it.replace("/callback", "/elsewhere") })
            fail("a callback to another address was accepted")
        } catch (expected: HostSignInException.CallbackMismatch) {
        }
        try {
            foreign.accessToken()
            fail("a token without sign-in")
        } catch (expected: HostSignInException.SignInRequired) {
        }
    }

    @Test
    fun aRevokedCoachAndADisconnectedAppAreRefused() {
        val ownerName = "owner-${UUID.randomUUID()}"
        val owner = signIn("athlete-app", ownerName).client()
        val athlete = owner.createAthlete("Synthetic athlete")
        val offer = owner.createGrantOffer(athlete.athleteId, listOf("read_workout_summaries"), "coach-app")
        val coach = signIn("coach-app", "coach-${UUID.randomUUID()}").client()
        val grant = coach.acceptGrantOffer(offer.code)
        assertEquals(listOf(athlete.athleteId), coach.roster().map { it.athleteId })
        assertTrue(coach.workoutSummaries(athlete.athleteId).workouts.isEmpty())
        owner.revokeGrant(athlete.athleteId, grant.grantId)
        assertEquals("not_found", code { coach.workoutSummaries(athlete.athleteId) })

        // The second app is not a main app, so its role is "app" (D343).
        val second = signIn("athlete-app-2", ownerName).client()
        assertEquals("app", second.athlete(athlete.athleteId).role)
        assertEquals("disconnected", owner.disconnectApp(athlete.athleteId, "athlete-app-2").state)
        assertEquals("app_disconnected", code { second.athlete(athlete.athleteId) })
        owner.connectApp(athlete.athleteId, "athlete-app-2")
        assertEquals("app", second.athlete(athlete.athleteId).role)
    }

    @Test
    fun anAppWithItsOwnSessionSuppliesTheToken() {
        val store = MemoryTokenStore()
        signIn("athlete-app", "own-${UUID.randomUUID()}", store)
        val token = store.load()!!.accessToken
        assertEquals("athlete-app", HostClient(hostUrl) { token }.me().clientId)
        assertEquals("sign_in_required", code { HostClient(hostUrl) { "not-a-token" }.me() })
    }
}
