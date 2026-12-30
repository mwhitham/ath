package ai.athleticstandard

import ai.athleticstandard.core.AccessOperation
import ai.athleticstandard.core.Category
import ai.athleticstandard.core.CategoryPermission
import ai.athleticstandard.core.DetailLevel
import ai.athleticstandard.core.RecordData
import ai.athleticstandard.core.RecordType
import ai.athleticstandard.core.SourceData
import ai.athleticstandard.core.SourceType
import ai.athleticstandard.host.AuthorizationBrowser
import ai.athleticstandard.host.ConnectorCapabilities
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
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import org.junit.runner.RunWith
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.ServerSocket
import java.net.URL
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.TimeZone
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

    /**
     * The connector part of [body], read by the public client from a one-reply server on
     * this device. The test host runs no connector, so this stands in for a host that does.
     */
    private fun connectorFrom(body: String): ConnectorCapabilities? =
        ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { server ->
            val reply = Thread {
                // A client that fails before it connects leaves accept() waiting until
                // the server closes. accept() then throws on this thread, where nothing
                // else would catch it and the test process would stop, so the test
                // reports the client's own failure instead.
                try {
                    server.accept().use { socket ->
                        val request = socket.getInputStream().bufferedReader()
                        do {
                            val line = request.readLine()
                        } while (!line.isNullOrEmpty())
                        val bytes = body.toByteArray()
                        socket.getOutputStream().apply {
                            write(("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n" +
                                "Content-Length: ${bytes.size}\r\nConnection: close\r\n\r\n").toByteArray())
                            write(bytes)
                            flush()
                        }
                    }
                } catch (closed: java.io.IOException) {
                }
            }
            reply.start()
            try {
                HostClient("http://127.0.0.1:${server.localPort}") { "" }.capabilities().connector
            } finally {
                reply.join(10_000)
            }
        }

    private fun code(body: () -> Unit): String? = try {
        body()
        null
    } catch (error: HostException) {
        error.code
    }

    /** The UTC day [days] days ago, `YYYY-MM-DD`. */
    private fun utcDay(days: Int): String {
        val format = SimpleDateFormat("yyyy-MM-dd", Locale.US).apply { timeZone = TimeZone.getTimeZone("UTC") }
        return format.format(Date(System.currentTimeMillis() - 86_400_000L * days))
    }

    /** A rowing workout from [sourceId] yesterday, inside the 90 days an approval shares by default. */
    private fun workout(sourceId: String): ByteArray {
        val day = utcDay(1)
        fun stamp(time: String) = """{"timestamp_text":"${day}T${time}Z","utc_offset_text":"Z",""" +
            """"utc_offset_meaning":"meaning_not_documented","timestamp_basis":"source_offset_timestamp"}"""
        return ("""{"source_id":"$sourceId","received_at":"${day}T08:00:00.000Z","received_at_basis":"local_write_time",""" +
            """"start_at":"${day}T07:00:00.000Z","end_at":"${day}T07:45:00.000Z",""" +
            """"input_start_timestamp":${stamp("07:00:00")},"input_end_timestamp":${stamp("07:45:00")},""" +
            """"activity_type":"rowing","source_reported_summaries":[]}""").toByteArray()
    }

    private val report = """{"report_type":"note","reported_at":"2026-11-21T08:00:00.000Z",""" +
        """"input_reported_at":{"timestamp_missing_reason":"not_applicable","utc_offset_missing_reason":"not_applicable"},""" +
        """"reported_via":"text","note":"Private words."}"""

    /** The record types of the current records [client] may see. */
    private fun sharedRecordTypes(client: HostClient, athleteId: String): List<String> {
        val records = JSONObject(client.sharedRecordsJson(athleteId).decodeToString()).getJSONArray("records")
        return List(records.length()) { records.getJSONObject(it).getString("record_type") }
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
    fun anAppSeesAndAddsOnlyWhatTheAthleteApproved() {
        val person = "approver-${UUID.randomUUID()}"
        val owner = signIn("athlete-app", person).client()
        val id = owner.createAthlete("Synthetic athlete").athleteId
        val sourceId = owner.send(owner.prepareRecordCreation(id, "source", source.toByteArray())).records[0].recordId
        owner.send(owner.prepareRecordCreation(id, "workout_session", workout(sourceId)))
        owner.send(owner.prepareRecordCreation(id, "athlete_report", report.toByteArray()))

        // An app that is not a main app sees nothing until the athlete approves it (D343).
        val tracker = signIn("tracker-app", person).client()
        assertEquals("app", tracker.athlete(id).role)
        assertEquals(emptyList<String>(), sharedRecordTypes(tracker, id))
        assertEquals("app_limited", code { tracker.recordsJson(id) })

        val workouts = CategoryPermission(Category.COMPLETED_WORKOUTS, DetailLevel.SUMMARY,
            listOf(AccessOperation.READ, AccessOperation.ADD, AccessOperation.DELETE))
        val recovery = CategoryPermission(Category.DAILY_RECOVERY, DetailLevel.DETAIL, listOf(AccessOperation.READ))
        val cardiac = CategoryPermission(Category.CARDIAC_MEDICAL, DetailLevel.SUMMARY, listOf(AccessOperation.READ))
        try {
            checkAppPermissions(listOf(cardiac))
            fail("an app was offered a private category")
        } catch (expected: AthleticStandardException.Refused) {
        }
        val asked = tracker.requestAppAccess(id, listOf(workouts, recovery))
        assertEquals(listOf(workouts, recovery), asked.requested)
        assertEquals(false, asked.main)
        assertEquals(listOf(workouts, recovery), owner.apps(id).first { it.clientId == "tracker-app" }.requested)

        // Recovery readings are restricted: the athlete confirms them first.
        assertEquals(listOf(Category.DAILY_RECOVERY), restrictedCategories(listOf(workouts, recovery)))
        assertEquals("refused", code { owner.approveApp(id, "tracker-app", listOf(workouts, recovery)) })
        val approved = owner.approveApp(id, "tracker-app", listOf(workouts, recovery), listOf(Category.DAILY_RECOVERY))
        assertEquals(listOf(Category.COMPLETED_WORKOUTS, Category.DAILY_RECOVERY), approved.access?.map { it.category })

        val access = tracker.myAccess(id)
        assertEquals("app", access.role)
        assertFalse(access.full)
        assertEquals(listOf(workouts.operations, recovery.operations), access.permissions.map { it.operations })
        assertEquals(listOf("workout_session"), sharedRecordTypes(tracker, id))
        assertTrue(tracker.freshness(id).categories.any { it.category == Category.COMPLETED_WORKOUTS })

        // It adds and deletes workouts, and nothing outside its categories.
        val addedId = tracker.send(tracker.prepareSharedRecordCreation(id, "workout_session", workout(sourceId)))
            .records[0].recordId
        assertEquals(listOf("workout_session", "workout_session"), sharedRecordTypes(tracker, id))
        val note = recordDataFromJson(RecordType.ATHLETE_REPORT, report.toByteArray())
        assertEquals("permission_denied", code { tracker.send(tracker.prepareSharedRecordCreation(id, note)) })
        tracker.send(tracker.prepareSharedDeletion(id, addedId, 1))
        assertEquals(listOf("workout_session"), sharedRecordTypes(tracker, id))

        // A main app has the whole record. The last main app keeps its mark.
        assertEquals(true, owner.makeMainApp(id, "tracker-app").main)
        assertEquals("owner", tracker.athlete(id).role)
        assertTrue(tracker.myAccess(id).full)
        assertEquals(false, owner.removeMainApp(id, "tracker-app").main)
        assertEquals("app", tracker.athlete(id).role)
        assertEquals("refused", code { owner.removeMainApp(id, "athlete-app") })
    }

    @Test
    fun capabilitiesReadTheConnectorOnlyWhenTheHostRunsOne() {
        // The test host runs no connector.
        assertNull(HostClient(hostUrl) { "" }.capabilities().connector)

        val capabilities = """"api_version":1,"athleticstandard_version":"3.3.0","storage":"directory",""" +
            """"permissions":["read_workout_summaries"],"operator_disclosure":"A test host.","open_enrollment":true"""
        val connector = """"mcp":"https://records.example.org/mcp",""" +
            """"protected_resource":"https://records.example.org/.well-known/oauth-protected-resource/mcp",""" +
            """"links":"wss://records.example.org/v1/links","account":"https://records.example.org/account","link_protocol":1"""
        assertNull(connectorFrom("{$capabilities}"))
        assertEquals(
            ConnectorCapabilities("https://records.example.org/mcp",
                "https://records.example.org/.well-known/oauth-protected-resource/mcp", "wss://records.example.org/v1/links", 1,
                "https://records.example.org/account", "computer-app"),
            connectorFrom("""{$capabilities,"connector":{$connector,"computer_client_id":"computer-app"}}"""),
        )
        // A host that names no computer app links no computer.
        val linksNone = connectorFrom("""{$capabilities,"connector":{$connector}}""")
        assertEquals("https://records.example.org/mcp", linksNone?.mcp)
        assertNull(linksNone?.computerClientId)
    }

    @Test
    fun anAppApprovedAheadIsNotUsedUntilItOpensTheRecord() {
        val person = "ahead-${UUID.randomUUID()}"
        val owner = signIn("athlete-app", person).client()
        val id = owner.createAthlete("Synthetic athlete").athleteId
        owner.makeMainApp(id, "training-app")
        fun used() = owner.apps(id).map { it.clientId to it.used }
        assertEquals(listOf("athlete-app" to true, "training-app" to false), used())
        signIn("training-app", person).client().recordsJson(id)
        assertEquals(listOf("athlete-app" to true, "training-app" to true), used())
    }

    @Test
    fun anAthleteSharesByCategoryAndReviewsWhoCanSee() {
        val capabilities = HostClient(hostUrl) { "" }.capabilities()
        assertEquals(dataCategories().size, capabilities.categories?.size)
        assertNotNull(capabilities.guardianAge)

        val owner = signIn("athlete-app", "sharer-${UUID.randomUUID()}").client()
        val id = owner.createAthlete("Synthetic athlete").athleteId
        val sourceId = owner.send(owner.prepareRecordCreation(id, "source", source.toByteArray())).records[0].recordId
        owner.send(owner.prepareRecordCreation(id, "workout_session", workout(sourceId)))

        // The athlete shares workouts and coaching notes with a coach, by category (D339).
        val workouts = CategoryPermission(Category.COMPLETED_WORKOUTS, DetailLevel.SUMMARY, listOf(AccessOperation.READ))
        val notes = CategoryPermission(Category.COACHING_NOTES, DetailLevel.SUMMARY,
            listOf(AccessOperation.READ, AccessOperation.ADD, AccessOperation.CHANGE))
        val offer = owner.createGrantOffer(id, listOf(workouts, notes), "coach-app", coachLabel = "Coach")
        assertEquals(setOf(Category.COMPLETED_WORKOUTS, Category.COACHING_NOTES), offer.access?.map { it.category }?.toSet())
        val coach = signIn("coach-app", "coach-${UUID.randomUUID()}").client()
        val grant = coach.acceptGrantOffer(offer.code)
        assertEquals("person", grant.recipientKind)
        val entry = coach.roster().first { it.athleteId == id }
        assertEquals(setOf(Category.COMPLETED_WORKOUTS, Category.COACHING_NOTES), entry.access?.map { it.category }?.toSet())
        assertEquals(listOf("workout_session"), sharedRecordTypes(coach, id))

        // The coach adds a note and withdraws it. The athlete is told (D347).
        val noteId = coach.send(coach.prepareSharedRecordCreation(id, "coaching_note", """{"note":"Easy week."}""".toByteArray()))
            .records[0].recordId
        coach.send(coach.prepareSharedWithdrawal(id, noteId, 1))
        assertEquals(listOf("coach_withdrew"), owner.notices(id).map { it.kind })

        // Each read is counted in the access log, which only the athlete sees (D345).
        assertTrue(owner.accessLog(id).any {
            it.clientId == "coach-app" && it.category == Category.COMPLETED_WORKOUTS && it.reads >= 1
        })
        assertEquals("permission_denied", code { coach.accessLog(id) })

        // The athlete narrows the grant to whether workouts exist (D348).
        val status = grant.access!!.first { it.category == Category.COMPLETED_WORKOUTS }.copy(detail = DetailLevel.STATUS)
        val narrowed = owner.setGrantAccess(id, grant.grantId, listOf(status))
        assertEquals(listOf(DetailLevel.STATUS), narrowed.grant.access?.map { it.detail })
        assertEquals(listOf(Category.COMPLETED_WORKOUTS), coach.myAccess(id).permissions.map { it.category })

        // A service adds measured data in its categories and reads nothing else (D344).
        val heart = CategoryPermission(Category.DAILY_HEART, DetailLevel.SUMMARY, listOf(AccessOperation.ADD))
        val service = owner.createServiceGrant(id, "sync-service", listOf(heart), listOf("polar"))
        assertEquals("service", service.recipientKind)
        assertEquals(listOf("polar"), service.providers)
        assertEquals(listOf(service.grantId), owner.serviceGrants(id).map { it.grantId })

        // The yearly review lists who can see the record, and removes the coach.
        val review = owner.accessReview(id)
        assertEquals(null, review.reviewedAt)
        assertEquals(review.dueAt, owner.athlete(id).accessReviewDueAt)
        assertEquals(setOf(grant.grantId, service.grantId), review.grants.map { it.grantId }.toSet())
        assertEquals(listOf("athlete-app"), review.apps.map { it.clientId })
        val done = owner.completeAccessReview(id, revokeGrants = listOf(grant.grantId))
        assertEquals(listOf(service.grantId), done.grants.map { it.grantId })
        assertTrue(done.dueAt > review.dueAt)
        assertEquals("not_found", code { coach.myAccess(id) })
    }

    @Test
    fun aGuardianDecidesWhoCanSeeAYoungAthletesRecord() {
        val owner = signIn("athlete-app", "young-${UUID.randomUUID()}").client()
        val id = owner.createAthlete("Synthetic athlete").athleteId
        val invitation = owner.createGuardianInvitation(id, utcDay(15 * 365))
        val guardian = signIn("athlete-app", "parent-${UUID.randomUUID()}").client()
        val accepted = guardian.acceptGuardianInvitation(invitation.code)
        assertEquals(id, accepted.athleteId)
        assertEquals(invitation.controlPassesOn, accepted.controlPassesOn)
        assertEquals("guardian", guardian.athlete(id).role)
        assertEquals(listOf(accepted.guardianPrincipalId), guardian.guardians(id).map { it.guardianPrincipalId })

        // Until control passes, the guardian decides who can see the record, and reads none of it (D346).
        val workouts = CategoryPermission(Category.COMPLETED_WORKOUTS, DetailLevel.SUMMARY, listOf(AccessOperation.READ))
        assertEquals("guardian_control", code { owner.createGrantOffer(id, listOf(workouts), "coach-app") })
        guardian.createGrantOffer(id, listOf(workouts), "coach-app")
        assertEquals(emptyList<String>(), sharedRecordTypes(guardian, id))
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
