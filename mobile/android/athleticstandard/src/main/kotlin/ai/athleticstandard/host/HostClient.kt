package ai.athleticstandard.host

import ai.athleticstandard.RecordHistory
import ai.athleticstandard.categoryFromName
import ai.athleticstandard.categoryName
import ai.athleticstandard.categoryPermissionsFromJson
import ai.athleticstandard.categoryPermissionsToJson
import ai.athleticstandard.core.Category
import ai.athleticstandard.core.CategoryPermission
import ai.athleticstandard.core.CurrentRecord
import ai.athleticstandard.core.RecordData
import ai.athleticstandard.core.RecordType
import ai.athleticstandard.currentRecordsFromJson
import ai.athleticstandard.recordDataToJson
import ai.athleticstandard.recordHistoryFromJson
import ai.athleticstandard.recordTypeName
import ai.athleticstandard.recordTypeOf
import android.net.Uri
import org.json.JSONArray
import org.json.JSONException
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.UUID

/**
 * An error reply from the host: the HTTP status, its stable code, and its message.
 * The host sends `{"error": {"code", "message"}}`. A failure to reach the host stays
 * an `IOException`. [code] is null when the reply had no error body.
 */
class HostException(val status: Int, val code: String?, message: String) :
    Exception("${code ?: "http_error"} ($status): $message")

/**
 * A write the client built but the host has not answered yet: its method, path, exact
 * body bytes, and `Idempotency-Key` (D261). Keep it with an unsent edit, across a
 * restart if needed, and send it again unchanged after a lost reply.
 */
data class PreparedWrite(
    val method: String,
    val path: List<String>,
    val body: ByteArray,
    val idempotencyKey: String,
    val contentType: String = "application/json",
) {
    override fun equals(other: Any?): Boolean = other is PreparedWrite && method == other.method &&
        path == other.path && body.contentEquals(other.body) && idempotencyKey == other.idempotencyKey &&
        contentType == other.contentType

    override fun hashCode(): Int = listOf(method, path, body.contentHashCode(), idempotencyKey, contentType).hashCode()

    /** The write as JSON text, to store with the app's unsent edits. */
    fun toJson(): String = JSONObject()
        .put("method", method)
        .put("path", JSONArray(path))
        .put("body", android.util.Base64.encodeToString(body, android.util.Base64.NO_WRAP))
        .put("idempotency_key", idempotencyKey)
        .put("content_type", contentType)
        .toString()

    companion object {
        fun fromJson(text: String): PreparedWrite {
            val json = JSONObject(text)
            val path = json.getJSONArray("path")
            return PreparedWrite(
                json.getString("method"),
                List(path.length()) { path.getString(it) },
                android.util.Base64.decode(json.getString("body"), android.util.Base64.NO_WRAP),
                json.getString("idempotency_key"),
                json.getString("content_type"),
            )
        }
    }
}

data class WriteResult(val databaseRevision: Long, val records: List<WrittenRecord>)
data class WrittenRecord(val recordId: String, val revision: Long)
data class ProtectedResource(val resource: String, val authorizationServers: List<String>)
data class Capabilities(
    val apiVersion: Int,
    val athleticstandardVersion: String,
    val storage: String,
    /** Who runs the host and where it keeps records. Show it before the person signs in. */
    val operatorDisclosure: String,
    val openEnrollment: Boolean,
    /** Every data category, from a host of 3.2.0 or later (D339). */
    val categories: List<Category>?,
    /** The age at which a guardian's control passes to the athlete (D346). */
    val guardianAge: Int?,
    /** The hosted connector, from a host of 3.3.0 or later that runs one. Null when the host runs none. */
    val connector: ConnectorCapabilities? = null,
)

/**
 * The hosted connector in `GET /v1/capabilities`: the address chat apps reach records
 * through, and the one a computer keeps open after `ath mcp link`.
 */
data class ConnectorCapabilities(
    /** The connector's address for chat apps, which is also the audience of their tokens. */
    val mcp: String,
    /** The address of the connector's protected-resource metadata (RFC 9728). */
    val protectedResource: String,
    /** The WebSocket address a linked computer keeps open. */
    val links: String,
    /** The version of the messages on a computer link. */
    val linkProtocol: Int,
    /** The athlete's account page: the approved chat apps, the linked computers, and the consents. */
    val account: String,
    /** The client ID of the app that `ath mcp link` signs in with. Null when the host links no computer. */
    val computerClientId: String? = null,
)
data class Me(val principalId: String, val clientId: String, val coachId: String, val athletes: List<String>)
data class CreatedAthlete(val athleteId: String, val databaseRevision: Long, val operatorDisclosure: String)
data class OwnedAthlete(val athleteId: String, val displayName: String?, val state: String)
data class AthleteInfo(
    val athleteId: String,
    /**
     * `owner` through a main app, `app` through any other app the owner uses, `coach`,
     * `service`, or `guardian` (D343).
     */
    val role: String,
    val state: String,
    val operatorDisclosure: String,
    /** For the owner through a main app only. */
    val databaseRevision: Long?,
    /** For the owner: when the yearly access review is due (D345). */
    val accessReviewDueAt: String?,
)
data class Change(val databaseRevision: Long, val recordId: String, val recordRevision: Long, val kind: String)
data class ChangesPage(val from: Long, val to: Long, val complete: Boolean, val changes: List<Change>)

/**
 * An app on a record's list (D270, D343): an app the owner used with the record, or one
 * the athlete approved ahead, before the app first opened it.
 */
data class ConnectedApp(
    val clientId: String,
    /** `connected` or `disconnected`. */
    val state: String,
    /** True for the app that made the request. */
    val thisApp: Boolean,
    /**
     * When the app joined the record's list, by its first use or by an approval ahead, or
     * when it was last connected again.
     */
    val connectedAt: String,
    /** The host updates it at most once an hour. For an app approved ahead that has not used the record yet, the same as [connectedAt]. */
    val lastUsedAt: String,
    val disconnectedAt: String?,
    /**
     * True for a main app, which has the whole record (D343). Null from a host older
     * than 3.2.0, where every connected app has the whole record.
     */
    val main: Boolean?,
    /** What the athlete approved for an app that is not a main app. */
    val access: List<CategoryPermission>?,
    /** What the app asked for. */
    val requested: List<CategoryPermission>?,
    val requestedAt: String?,
    val approvedAt: String?,
    /**
     * False for an app the athlete approved ahead that has not used this record yet. Such
     * an app never counts as the athlete's last way in. Null from a host older than 3.3.0,
     * where every app on the list has used the record.
     */
    val used: Boolean? = null,
)

/** What the caller may see and do with one record. */
data class MyAccess(
    /** `owner`, `app`, `coach`, `service`, or `guardian`, as [AthleteInfo] has it. */
    val role: String,
    /** `person`, `app`, or `service`. */
    val recipientKind: String?,
    /** True for the owner through a main app: the whole record, with nothing left out. */
    val full: Boolean,
    /** The categories the caller may see and what it may do with each. */
    val permissions: List<CategoryPermission>,
    /** When the whole permission ends. */
    val endsAt: String?,
)

/**
 * When each category the caller may see last arrived, and how each provider connection
 * stands. It names no devices (D339).
 */
data class Freshness(val categories: List<Freshness.CategoryArrival>, val connections: List<Freshness.Connection>) {
    /** [lastArrivedAt] is null when no record of the category has arrived. */
    data class CategoryArrival(val category: Category, val lastArrivedAt: String?)

    /** [state] is `working`, `needs_reconnecting`, or `failing`. */
    data class Connection(val provider: String, val state: String, val reason: String?, val updatedAt: String)
}

/** A one-time code the athlete gives a coach. */
data class GrantOffer(
    val code: String,
    val expiresAt: String,
    /** The 3.0.0 names whose reach the offer fully holds (D348). */
    val permissions: List<String>,
    /** The coach app that can accept the offer. */
    val clientId: String,
    /** What the coach may see and do, by data category (D339). */
    val access: List<CategoryPermission>?,
    /** When the grant ends. */
    val endsAt: String?,
)

/** A grant: one coach, through one app, for one athlete, or one service (D344). */
data class Grant(
    val grantId: String,
    val resourceId: String,
    val clientId: String,
    /** The 3.0.0 names whose reach the grant fully holds (D348). */
    val permissions: List<String>,
    /** The recipient: the coach, or for a service grant, the service. */
    val coachPrincipalId: String,
    val coachLabel: String?,
    val createdAt: String,
    val revokedAt: String?,
    /** `person` for a coach, or `service`. */
    val recipientKind: String?,
    /** What the recipient may see and do, by data category (D339). */
    val access: List<CategoryPermission>?,
    /** When the grant ends. */
    val endsAt: String?,
    /** For a service grant: the providers the service fetches. */
    val providers: List<String>?,
    /** For a service grant: it serves this athlete only (D354). */
    val singleAthlete: Boolean?,
)

/** A narrowed grant, and the athlete's new access epoch. A recipient write that checked an older one fails. */
data class ChangedGrant(val grant: Grant, val accessEpoch: Long)

data class RosterEntry(
    val athleteId: String,
    val displayName: String?,
    /** The 3.0.0 names whose reach the grant fully holds (D348). */
    val permissions: List<String>,
    val grantId: String,
    /** What the coach may see and do, by data category (D339). */
    val access: List<CategoryPermission>?,
    /** When the grant ends. */
    val endsAt: String?,
)

/** The yearly review: who can see what (D345). [reviewedAt] is null until the first review is done. */
data class AccessReview(
    val dueAt: String,
    val reviewedAt: String?,
    /** The grants in force, to coaches and to services. */
    val grants: List<Grant>,
    val apps: List<ConnectedApp>,
)

/** Who read a category, through which app, on one UTC day, and how often (D345). */
data class AccessLogEntry(
    /** `person`, `app`, or `service`. */
    val recipientKind: String,
    val recipientId: String,
    val clientId: String,
    val category: Category,
    val day: String,
    val reads: Long,
    val lastReadAt: String,
)

/**
 * Something the athlete is told: a coach changed or withdrew a record (D347), or a
 * guardian's control passed to the athlete (D346). [kind] is such as `coach_changed`,
 * `coach_withdrew`, or `guardian_control_passed`.
 */
data class Notice(
    val noticeId: String,
    val kind: String,
    /** Who caused it. */
    val actor: String,
    val recordId: String?,
    val revision: Long?,
    /** What happened, in one sentence. */
    val detail: String,
    val createdAt: String,
)

/** A one-time code the athlete gives a guardian, and the day control passes to the athlete (D346). */
data class GuardianInvitation(val code: String, val expiresAt: String, val controlPassesOn: String)

/**
 * A guardian of one record. Until [controlPassesOn] the guardian, not the athlete, decides who
 * can see the record, and reads no records (D346).
 */
data class Guardian(
    val athleteId: String,
    val guardianPrincipalId: String,
    val controlPassesOn: String,
    val createdAt: String,
    val endedAt: String?,
)
data class WorkoutSummary(
    val recordId: String,
    val revision: Long,
    val startAt: String,
    val endAt: String,
    val activityType: String?,
)
data class WorkoutPage(val workouts: List<WorkoutSummary>, val next: String?)

/**
 * A client for version 1 of the `ath-host` API (D330). It sends an OAuth access token
 * with each request; the host checks it and applies the athlete's grants. The client
 * never holds database credentials (D266).
 *
 * Every call does network work on the calling thread: call it away from the main
 * thread. [accessToken] returns a current token; [HostSignIn.client] passes one that
 * refreshes. An app that already has a session for this host passes its own.
 * Connecting does not link a local file or upload it.
 */
class HostClient(
    val baseUrl: String,
    private val accessToken: () -> String,
) {
    /** The host's resource identifier and its sign-in provider (RFC 9728). No token. */
    fun protectedResource(): ProtectedResource {
        val json = JSONObject(send("GET", listOf(".well-known", "oauth-protected-resource"), signedIn = false).text())
        return ProtectedResource(json.getString("resource"), json.getJSONArray("authorization_servers").strings())
    }

    /** The API version, the storage kind, and who runs the host. No token. */
    fun capabilities(): Capabilities =
        capabilitiesFromJson(send("GET", listOf("v1", "capabilities"), signedIn = false).text())

    fun me(): Me {
        val json = JSONObject(send("GET", listOf("v1", "me")).text())
        return Me(json.getString("principal_id"), json.getString("client_id"), json.getString("coach_id"),
            json.getJSONArray("athletes").strings())
    }

    fun createAthlete(displayName: String? = null, invitation: String? = null): CreatedAthlete {
        val body = JSONObject()
        displayName?.let { body.put("display_name", it) }
        invitation?.let { body.put("invitation", it) }
        val json = JSONObject(send("POST", listOf("v1", "athletes"), body = body.toString().toByteArray()).text())
        return CreatedAthlete(json.getString("athlete_id"), json.getLong("database_revision"),
            json.getString("operator_disclosure"))
    }

    fun athletes(): List<OwnedAthlete> {
        val list = JSONObject(send("GET", listOf("v1", "athletes")).text()).getJSONArray("athletes")
        return List(list.length()) {
            val item = list.getJSONObject(it)
            OwnedAthlete(item.getString("athlete_id"), item.optStringOrNull("display_name"), item.getString("state"))
        }
    }

    fun athlete(athleteId: String): AthleteInfo {
        val json = JSONObject(send("GET", listOf("v1", "athletes", athleteId)).text())
        return AthleteInfo(json.getString("athlete_id"), json.getString("role"), json.getString("state"),
            json.getString("operator_disclosure"),
            if (json.isNull("database_revision")) null else json.optLong("database_revision"),
            json.optStringOrNull("access_review_due_at"))
    }

    /**
     * Current records, oldest first, as the host's UTF-8 JSON reply
     * `{"records": [...]}`. Pass it to `RecordSnapshotBuilder.addRecords` to calculate
     * on the phone.
     */
    fun recordsJson(athleteId: String, recordType: String? = null, limit: Int? = null): ByteArray {
        val query = mutableListOf<Pair<String, String>>()
        recordType?.let { query += "record_type" to it }
        limit?.let { query += "limit" to it.toString() }
        return send("GET", listOf("v1", "athletes", athleteId, "records"), query = query)
    }

    /** One record and its complete history, as `{"record": {...}, "revisions": [...]}`. */
    fun recordJson(athleteId: String, recordId: String): ByteArray =
        send("GET", listOf("v1", "athletes", athleteId, "records", recordId))

    /** Current records, oldest first, as the generated record types (D329). */
    fun records(athleteId: String, recordType: RecordType? = null, limit: Int? = null): List<CurrentRecord> =
        currentRecordsFromJson(recordsJson(athleteId, recordType?.let { recordTypeName(it) }, limit))

    /** One record and every retained revision, oldest first, as the generated types. */
    fun record(athleteId: String, recordId: String): RecordHistory =
        recordHistoryFromJson(recordJson(athleteId, recordId))

    /** The changes since a database revision (D263). */
    fun changes(athleteId: String, since: Long): ChangesPage {
        val json = JSONObject(
            send("GET", listOf("v1", "athletes", athleteId, "changes"), query = listOf("since" to since.toString()))
                .text(),
        )
        val list = json.getJSONArray("changes")
        return ChangesPage(json.getLong("from"), json.getLong("to"), json.getBoolean("complete"), List(list.length()) {
            val item = list.getJSONObject(it)
            Change(item.getLong("database_revision"), item.getString("record_id"), item.getLong("record_revision"),
                item.getString("kind"))
        })
    }

    /** The complete package as a zip. */
    fun export(athleteId: String): ByteArray =
        send("GET", listOf("v1", "athletes", athleteId, "export"), accept = "application/zip")

    /**
     * The apps on a record's list: each app the owner has used with it, and each app
     * approved ahead that has not used it yet.
     */
    fun apps(athleteId: String): List<ConnectedApp> {
        val list = JSONObject(send("GET", listOf("v1", "athletes", athleteId, "apps")).text()).getJSONArray("apps")
        return List(list.length()) { app(list.getJSONObject(it)) }
    }

    /**
     * Disconnect an app from a record (D270). Its next request gets `app_disconnected`. The
     * last connected main app that has used the record cannot be disconnected: the host
     * answers `refused`. A main app approved ahead that has not used the record does not
     * count.
     */
    fun disconnectApp(athleteId: String, clientId: String): ConnectedApp =
        app(JSONObject(send("DELETE", listOf("v1", "athletes", athleteId, "apps", clientId)).text()).getJSONObject("app"))

    fun connectApp(athleteId: String, clientId: String): ConnectedApp =
        app(JSONObject(send("PUT", listOf("v1", "athletes", athleteId, "apps", clientId)).text()).getJSONObject("app"))

    /**
     * The calling app asks the athlete for categories (D343). Until the athlete approves
     * the request from a main app, an app that is not a main app reads only
     * `data_freshness`. A private category is never offered to an app;
     * `checkAppPermissions` finds such a problem before the request is sent.
     */
    fun requestAppAccess(athleteId: String, access: List<CategoryPermission>): ConnectedApp {
        val body = joined(listOf("access" to permissionsJson(access)))
        return app(JSONObject(send("PUT", listOf("v1", "athletes", athleteId, "app-request"), body = body).text()))
    }

    /**
     * Approve what an app may see and do, from a main app. The approval may trim what
     * the app asked for, which [apps] lists as `requested`. `restrictedCategories` names
     * the categories the athlete must confirm first; pass them as [confirmedRestricted]
     * once the athlete has confirmed each one. The host refuses an approval without them.
     * The app need not have opened the record yet: approved ahead, its first sign-in reads
     * what the athlete chose.
     */
    fun approveApp(
        athleteId: String,
        clientId: String,
        access: List<CategoryPermission>,
        confirmedRestricted: List<Category> = emptyList(),
    ): ConnectedApp {
        val fields = mutableListOf("access" to permissionsJson(access))
        if (confirmedRestricted.isNotEmpty()) {
            fields += "confirm_restricted" to JSONArray(confirmedRestricted.map { categoryName(it) }).toString()
        }
        val path = listOf("v1", "athletes", athleteId, "apps", clientId, "access")
        return app(JSONObject(send("PUT", path, body = joined(fields)).text()))
    }

    /**
     * Make an app a main app, from a main app. A main app has the whole record. The app
     * need not have opened the record yet: marked ahead, its first sign-in gets the whole
     * record.
     */
    fun makeMainApp(athleteId: String, clientId: String): ConnectedApp =
        app(JSONObject(send("PUT", listOf("v1", "athletes", athleteId, "apps", clientId, "main")).text()))

    /**
     * Remove the main-app mark from an app, from a main app. The app keeps only what the
     * athlete approved for it. The last connected main app that has used the record keeps
     * its mark: the host answers `refused`. A main app approved ahead that has not used the
     * record does not count.
     */
    fun removeMainApp(athleteId: String, clientId: String): ConnectedApp =
        app(JSONObject(send("DELETE", listOf("v1", "athletes", athleteId, "apps", clientId, "main")).text()))

    /** A new record. `data` is the record's data as UTF-8 JSON, kept byte for byte. */
    fun prepareRecordCreation(
        athleteId: String,
        recordType: String,
        data: ByteArray,
        recordId: String? = null,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite {
        val fields = mutableListOf("data" to jsonObject(data), "record_type" to JSONObject.quote(recordType))
        recordId?.let { fields += "record_id" to JSONObject.quote(it) }
        return PreparedWrite("POST", listOf("v1", "athletes", athleteId, "records"), joined(fields), idempotencyKey)
    }

    /** A new record from the generated types. The case of [data] names the record type. */
    fun prepareRecordCreation(
        athleteId: String,
        data: RecordData,
        recordId: String? = null,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite = prepareRecordCreation(
        athleteId, recordTypeName(recordTypeOf(data)), recordDataToJson(data), recordId, idempotencyKey,
    )

    /**
     * A correction of [record] with the complete new [data], at the revision the person
     * edited. If the record changed since, the host answers `stale`; keep the person's
     * edit for review.
     */
    fun prepareCorrection(
        athleteId: String,
        record: CurrentRecord,
        data: RecordData,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite = prepareCorrection(
        athleteId, record.recordId, record.currentRevision.toLong(), recordDataToJson(data), idempotencyKey,
    )

    /**
     * A correction: the complete new data, and the revision the person edited. If the
     * record changed since, the host answers `stale`; keep the person's edit for review.
     */
    fun prepareCorrection(
        athleteId: String,
        recordId: String,
        expectedRevision: Long,
        data: ByteArray,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite = PreparedWrite(
        "POST",
        listOf("v1", "athletes", athleteId, "records", recordId, "corrections"),
        joined(listOf("data" to jsonObject(data), "expected_revision" to expectedRevision.toString())),
        idempotencyKey,
    )

    fun prepareDeletion(
        athleteId: String,
        recordId: String,
        expectedRevision: Long,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite = PreparedWrite(
        "POST",
        listOf("v1", "athletes", athleteId, "records", recordId, "deletion"),
        joined(listOf("expected_revision" to expectedRevision.toString())),
        idempotencyKey,
    )

    /** Send a prepared write. The same write sent again is answered with the first result. */
    fun send(write: PreparedWrite): WriteResult {
        val json = JSONObject(
            send(write.method, write.path, body = write.body, contentType = write.contentType,
                idempotencyKey = write.idempotencyKey).text(),
        )
        val list = json.getJSONArray("records")
        return WriteResult(json.getLong("database_revision"), List(list.length()) {
            val item = list.getJSONObject(it)
            WrittenRecord(item.getString("record_id"), item.getLong("revision"))
        })
    }

    // Shared records (D340). An app that is not a main app reads and writes here, within
    // the categories the athlete approved, as a coach does within a grant. Each record
    // leaves out every part the caller may not see, so it can lack fields the full
    // record requires; the reads return the host's JSON for that reason.

    /** What the caller may see and do with a record. */
    fun myAccess(athleteId: String): MyAccess {
        val json = JSONObject(send("GET", listOf("v1", "athletes", athleteId, "access")).text())
        return MyAccess(json.getString("role"), json.optStringOrNull("recipient_kind"), json.getBoolean("full"),
            permissions(json.getJSONArray("permissions")), json.optStringOrNull("ends_at"))
    }

    /** When each category the caller may see last arrived, and how each provider connection stands. */
    fun freshness(athleteId: String): Freshness {
        val json = JSONObject(send("GET", listOf("v1", "athletes", athleteId, "freshness")).text())
        val categories = json.getJSONArray("categories")
        val connections = json.getJSONArray("connections")
        return Freshness(
            List(categories.length()) {
                val item = categories.getJSONObject(it)
                Freshness.CategoryArrival(category(item.getString("category")), item.optStringOrNull("last_arrived_at"))
            },
            List(connections.length()) {
                val item = connections.getJSONObject(it)
                Freshness.Connection(item.getString("provider"), item.getString("state"),
                    item.optStringOrNull("reason"), item.getString("updated_at"))
            },
        )
    }

    /**
     * Current records the caller may see, oldest first, as the host's UTF-8 JSON reply
     * `{"records": [...], "next": ...}`. Pass `next` as [after] for the following page;
     * it is null on the last page. The host caps [limit] at its page size.
     */
    fun sharedRecordsJson(athleteId: String, recordType: String? = null, limit: Int? = null, after: String? = null): ByteArray {
        val query = mutableListOf<Pair<String, String>>()
        recordType?.let { query += "record_type" to it }
        limit?.let { query += "limit" to it.toString() }
        after?.let { query += "after" to it }
        return send("GET", listOf("v1", "athletes", athleteId, "shared", "records"), query = query)
    }

    /** One record the caller may see and its revisions, as `{"record": {...}, "revisions": [...]}`. */
    fun sharedRecordJson(athleteId: String, recordId: String): ByteArray =
        send("GET", listOf("v1", "athletes", athleteId, "shared", "records", recordId))

    /** A recording's current readings, when the caller may see the recording, as the host's JSON reply. */
    fun sharedRecordingJson(athleteId: String, recordId: String): ByteArray =
        send("GET", listOf("v1", "athletes", athleteId, "shared", "recordings", recordId))

    /**
     * A new record within the caller's categories. `data` is the record's data as UTF-8
     * JSON, kept byte for byte. Send it again unchanged after a lost reply (D261).
     */
    fun prepareSharedRecordCreation(
        athleteId: String,
        recordType: String,
        data: ByteArray,
        recordId: String? = null,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite {
        val fields = mutableListOf("data" to jsonObject(data), "record_type" to JSONObject.quote(recordType))
        recordId?.let { fields += "record_id" to JSONObject.quote(it) }
        return PreparedWrite("POST", listOf("v1", "athletes", athleteId, "shared", "records"), joined(fields),
            idempotencyKey)
    }

    /** A new record within the caller's categories, from the generated types. */
    fun prepareSharedRecordCreation(
        athleteId: String,
        data: RecordData,
        recordId: String? = null,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite = prepareSharedRecordCreation(
        athleteId, recordTypeName(recordTypeOf(data)), recordDataToJson(data), recordId, idempotencyKey,
    )

    /**
     * A change to a record the caller may change: an app within its categories, a coach
     * only what they wrote (D347). `data` is the complete new data. If the record changed
     * since [expectedRevision], the host answers `stale`.
     */
    fun prepareSharedCorrection(
        athleteId: String,
        recordId: String,
        expectedRevision: Long,
        data: ByteArray,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite = PreparedWrite(
        "POST",
        listOf("v1", "athletes", athleteId, "shared", "records", recordId, "corrections"),
        joined(listOf("data" to jsonObject(data), "expected_revision" to expectedRevision.toString())),
        idempotencyKey,
    )

    /**
     * A change from the generated types. A shared record can lack fields the full record
     * requires, so the caller names its ID and revision.
     */
    fun prepareSharedCorrection(
        athleteId: String,
        recordId: String,
        expectedRevision: Long,
        data: RecordData,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite = prepareSharedCorrection(athleteId, recordId, expectedRevision, recordDataToJson(data),
        idempotencyKey)

    /** A deletion of a record the caller may delete: an app within its categories. A coach withdraws instead. */
    fun prepareSharedDeletion(
        athleteId: String,
        recordId: String,
        expectedRevision: Long,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite = PreparedWrite(
        "POST",
        listOf("v1", "athletes", athleteId, "shared", "records", recordId, "deletion"),
        joined(listOf("expected_revision" to expectedRevision.toString())),
        idempotencyKey,
    )

    /**
     * A coach withdraws a record they wrote: a new revision with status `cancelled`. Every
     * version is kept, and the athlete is told (D347).
     */
    fun prepareSharedWithdrawal(
        athleteId: String,
        recordId: String,
        expectedRevision: Long,
        idempotencyKey: String = UUID.randomUUID().toString(),
    ): PreparedWrite = PreparedWrite(
        "POST",
        listOf("v1", "athletes", athleteId, "shared", "records", recordId, "withdrawal"),
        joined(listOf("expected_revision" to expectedRevision.toString())),
        idempotencyKey,
    )

    /** Offer a coach access, through the coach app named by `coachClientId`. */
    fun createGrantOffer(athleteId: String, permissions: List<String>, coachClientId: String): GrantOffer {
        val body = JSONObject().put("permissions", JSONArray(permissions)).put("client_id", coachClientId)
        val json = JSONObject(
            send("POST", listOf("v1", "athletes", athleteId, "grant-offers"), body = body.toString().toByteArray()).text(),
        )
        return offer(json)
    }

    /**
     * Offer a coach access by data category (D339). The host adds a window of the 90 days
     * before the offer to each category that names none (D345). `restrictedCategories`
     * names the categories the athlete must confirm; pass them as [confirmedRestricted] once
     * the athlete has confirmed each one. A private category needs its own [endsAt].
     * [copyFromGrant] starts from another coach's grant, and [access] is added to it.
     */
    fun createGrantOffer(
        athleteId: String,
        access: List<CategoryPermission>,
        coachClientId: String,
        endsAt: String? = null,
        confirmedRestricted: List<Category> = emptyList(),
        copyFromGrant: String? = null,
        coachLabel: String? = null,
        validSeconds: Long? = null,
    ): GrantOffer {
        val fields = mutableListOf("access" to permissionsJson(access), "client_id" to JSONObject.quote(coachClientId))
        endsAt?.let { fields += "ends_at" to JSONObject.quote(it) }
        if (confirmedRestricted.isNotEmpty()) {
            fields += "confirm_restricted" to JSONArray(confirmedRestricted.map { categoryName(it) }).toString()
        }
        copyFromGrant?.let { fields += "copy_from_grant" to JSONObject.quote(it) }
        coachLabel?.let { fields += "coach_label" to JSONObject.quote(it) }
        validSeconds?.let { fields += "valid_seconds" to it.toString() }
        val path = listOf("v1", "athletes", athleteId, "grant-offers")
        return offer(JSONObject(send("POST", path, body = joined(fields)).text()))
    }

    /** Every grant on the owner's record, to coaches and to services, revoked ones included. */
    fun grants(athleteId: String): List<Grant> {
        val list = JSONObject(send("GET", listOf("v1", "athletes", athleteId, "grants")).text()).getJSONArray("grants")
        return List(list.length()) { grant(list.getJSONObject(it)) }
    }

    fun revokeGrant(athleteId: String, grantId: String) {
        send("DELETE", listOf("v1", "athletes", athleteId, "grants", grantId))
    }

    // Sharing by category, the review, and guardians (D339–D346). While a guardian has
    // control of a record, the guardian makes these calls and the athlete's own call gets
    // `guardian_control`.

    /**
     * Narrow a grant: the categories it keeps, each at the same or a lower level, the same
     * or fewer operations, and the same or a shorter window, and an end date. Nothing may
     * widen; a wider grant needs a new offer (D348).
     */
    fun setGrantAccess(
        athleteId: String,
        grantId: String,
        access: List<CategoryPermission>,
        endsAt: String? = null,
    ): ChangedGrant {
        val fields = mutableListOf("access" to permissionsJson(access))
        endsAt?.let { fields += "ends_at" to JSONObject.quote(it) }
        val path = listOf("v1", "athletes", athleteId, "grants", grantId, "access")
        val json = JSONObject(send("PUT", path, body = joined(fields)).text())
        return ChangedGrant(grant(json.getJSONObject("grant")), json.getLong("access_epoch"))
    }

    /**
     * Let a service add measured data in some categories, for the providers it fetches
     * (D344). [clientId] must be a service the host names. A service reads nothing but
     * `data_freshness`. Garmin needs [singleAthlete] (D354).
     */
    fun createServiceGrant(
        athleteId: String,
        clientId: String,
        access: List<CategoryPermission>,
        providers: List<String>,
        singleAthlete: Boolean? = null,
        label: String? = null,
    ): Grant {
        val fields = mutableListOf(
            "access" to permissionsJson(access),
            "client_id" to JSONObject.quote(clientId),
            "providers" to JSONArray(providers).toString(),
        )
        singleAthlete?.let { fields += "single_athlete" to it.toString() }
        label?.let { fields += "label" to JSONObject.quote(it) }
        val path = listOf("v1", "athletes", athleteId, "service-grants")
        return grant(JSONObject(send("POST", path, body = joined(fields)).text()))
    }

    /** The record's service grants, revoked ones included. */
    fun serviceGrants(athleteId: String): List<Grant> {
        val list = JSONObject(send("GET", listOf("v1", "athletes", athleteId, "service-grants")).text())
            .getJSONArray("grants")
        return List(list.length()) { grant(list.getJSONObject(it)) }
    }

    /** The yearly review: when it is due, and every grant and app that can see the record (D345). */
    fun accessReview(athleteId: String): AccessReview =
        review(JSONObject(send("GET", listOf("v1", "athletes", athleteId, "access-review")).text()))

    /**
     * Mark the yearly review done. Grants named in [revokeGrants] are revoked and apps named
     * in [disconnectApps] are disconnected in the same request.
     */
    fun completeAccessReview(
        athleteId: String,
        revokeGrants: List<String> = emptyList(),
        disconnectApps: List<String> = emptyList(),
    ): AccessReview {
        val fields = mutableListOf<Pair<String, String>>()
        if (revokeGrants.isNotEmpty()) fields += "revoke_grants" to JSONArray(revokeGrants).toString()
        if (disconnectApps.isNotEmpty()) fields += "disconnect_apps" to JSONArray(disconnectApps).toString()
        val path = listOf("v1", "athletes", athleteId, "access-review")
        return review(JSONObject(send("POST", path, body = joined(fields)).text()))
    }

    /**
     * Who read which category, through which app, on each day (D345). [from] and [to] are
     * days, `YYYY-MM-DD`; the host's defaults are 90 days ago and today.
     */
    fun accessLog(athleteId: String, from: String? = null, to: String? = null): List<AccessLogEntry> {
        val query = mutableListOf<Pair<String, String>>()
        from?.let { query += "from" to it }
        to?.let { query += "to" to it }
        val list = JSONObject(send("GET", listOf("v1", "athletes", athleteId, "access-log"), query = query).text())
            .getJSONArray("entries")
        return List(list.length()) {
            val item = list.getJSONObject(it)
            AccessLogEntry(item.getString("recipient_kind"), item.getString("recipient_id"),
                item.getString("client_id"), category(item.getString("category")), item.getString("day"),
                item.getLong("reads"), item.getString("last_read_at"))
        }
    }

    /**
     * What the athlete is told, newest first: a coach changed or withdrew a record, or a
     * guardian's control passed to the athlete.
     */
    fun notices(athleteId: String): List<Notice> {
        val list = JSONObject(send("GET", listOf("v1", "athletes", athleteId, "notices")).text())
            .getJSONArray("notices")
        return List(list.length()) {
            val item = list.getJSONObject(it)
            Notice(item.getString("notice_id"), item.getString("kind"), item.getString("actor"),
                item.optStringOrNull("record_id"), if (item.isNull("revision")) null else item.getLong("revision"),
                item.getString("detail"), item.getString("created_at"))
        }
    }

    /**
     * Invite a guardian for an athlete younger than the host's `guardianAge` (D346). The
     * host uses [birthDate], `YYYY-MM-DD`, once to work out the day control passes, and does
     * not keep it. The guardian accepts the code with [acceptGuardianInvitation].
     */
    fun createGuardianInvitation(athleteId: String, birthDate: String, validSeconds: Long? = null): GuardianInvitation {
        val body = JSONObject().put("birth_date", birthDate)
        validSeconds?.let { body.put("valid_seconds", it) }
        val path = listOf("v1", "athletes", athleteId, "guardian-invitations")
        val json = JSONObject(send("POST", path, body = body.toString().toByteArray()).text())
        return GuardianInvitation(json.getString("code"), json.getString("expires_at"), json.getString("control_passes_on"))
    }

    /** Accept a guardian invitation as the signed-in person. A code works once. */
    fun acceptGuardianInvitation(code: String): Guardian {
        val body = JSONObject().put("code", code).toString().toByteArray()
        return guardian(JSONObject(send("POST", listOf("v1", "guardian-invitations", "accept"), body = body).text()))
    }

    /** The record's guardians, ended ones included. */
    fun guardians(athleteId: String): List<Guardian> {
        val list = JSONObject(send("GET", listOf("v1", "athletes", athleteId, "guardians")).text())
            .getJSONArray("guardians")
        return List(list.length()) { guardian(list.getJSONObject(it)) }
    }

    fun acceptGrantOffer(code: String): Grant {
        val body = JSONObject().put("code", code).toString().toByteArray()
        val json = JSONObject(send("POST", listOf("v1", "grant-offers", "accept"), body = body).text())
        return grant(json.getJSONObject("grant"))
    }

    fun roster(): List<RosterEntry> {
        val list = JSONObject(send("GET", listOf("v1", "roster")).text()).getJSONArray("athletes")
        return List(list.length()) {
            val item = list.getJSONObject(it)
            RosterEntry(item.getString("athlete_id"), item.optStringOrNull("display_name"),
                item.getJSONArray("permissions").strings(), item.getString("grant_id"),
                item.optJSONArray("access")?.let { permissions(it) }, item.optStringOrNull("ends_at"))
        }
    }

    fun workoutSummaries(athleteId: String, limit: Int? = null, after: String? = null): WorkoutPage {
        val query = mutableListOf<Pair<String, String>>()
        limit?.let { query += "limit" to it.toString() }
        after?.let { query += "after" to it }
        val json = JSONObject(send("GET", listOf("v1", "athletes", athleteId, "workouts"), query = query).text())
        val list = json.getJSONArray("workouts")
        return WorkoutPage(List(list.length()) {
            val item = list.getJSONObject(it)
            WorkoutSummary(item.getString("record_id"), item.getLong("revision"), item.getString("start_at"),
                item.getString("end_at"), item.optStringOrNull("activity_type"))
        }, json.optStringOrNull("next"))
    }

    private fun app(json: JSONObject) = ConnectedApp(
        json.getString("client_id"),
        json.getString("state"),
        json.getBoolean("this_app"),
        json.getString("connected_at"),
        json.getString("last_used_at"),
        json.optStringOrNull("disconnected_at"),
        if (json.isNull("main")) null else json.getBoolean("main"),
        json.optJSONArray("access")?.let { permissions(it) },
        json.optJSONArray("requested")?.let { permissions(it) },
        json.optStringOrNull("requested_at"),
        json.optStringOrNull("approved_at"),
        if (json.isNull("used")) null else json.getBoolean("used"),
    )

    private fun offer(json: JSONObject) = GrantOffer(
        json.getString("code"),
        json.getString("expires_at"),
        json.getJSONArray("permissions").strings(),
        json.getString("client_id"),
        json.optJSONArray("access")?.let { permissions(it) },
        json.optStringOrNull("ends_at"),
    )

    private fun grant(json: JSONObject) = Grant(
        json.getString("grant_id"),
        json.getString("resource_id"),
        json.getString("client_id"),
        json.getJSONArray("permissions").strings(),
        json.getString("coach_principal_id"),
        json.optStringOrNull("coach_label"),
        json.getString("created_at"),
        json.optStringOrNull("revoked_at"),
        json.optStringOrNull("recipient_kind"),
        json.optJSONArray("access")?.let { permissions(it) },
        json.optStringOrNull("ends_at"),
        json.optJSONArray("providers")?.strings(),
        if (json.isNull("single_athlete")) null else json.getBoolean("single_athlete"),
    )

    private fun review(json: JSONObject): AccessReview {
        val grants = json.getJSONArray("grants")
        val apps = json.getJSONArray("apps")
        return AccessReview(json.getString("due_at"), json.optStringOrNull("reviewed_at"),
            List(grants.length()) { grant(grants.getJSONObject(it)) }, List(apps.length()) { app(apps.getJSONObject(it)) })
    }

    private fun guardian(json: JSONObject) = Guardian(
        json.getString("athlete_id"),
        json.getString("guardian_principal_id"),
        json.getString("control_passes_on"),
        json.getString("created_at"),
        json.optStringOrNull("ended_at"),
    )

    /** Permissions from the host's JSON, read and checked by the core. */
    private fun permissions(array: JSONArray): List<CategoryPermission> =
        categoryPermissionsFromJson(array.toString().toByteArray(Charsets.UTF_8))

    private fun permissionsJson(permissions: List<CategoryPermission>): String =
        categoryPermissionsToJson(permissions).decodeToString()

    private fun jsonObject(data: ByteArray): String {
        val text = data.decodeToString()
        JSONObject(text) // must be a JSON object
        return text
    }

    /** `{"key": value, ...}` from encoded values, keys sorted, so a write built twice has the same bytes. */
    private fun joined(fields: List<Pair<String, String>>): ByteArray =
        fields.sortedBy { it.first }.joinToString(",", "{", "}") { "${JSONObject.quote(it.first)}:${it.second}" }
            .toByteArray(Charsets.UTF_8)

    private fun url(path: List<String>, query: List<Pair<String, String>>): URL {
        val base = baseUrl.trimEnd('/')
        val encoded = path.joinToString("/") { segment ->
            if (segment == "." || segment == "..") segment.replace(".", "%2E") else Uri.encode(segment)
        }
        val search = if (query.isEmpty()) "" else query.joinToString("&", "?") { "${Uri.encode(it.first)}=${Uri.encode(it.second)}" }
        return URL("$base/$encoded$search")
    }

    private fun send(
        method: String,
        path: List<String>,
        query: List<Pair<String, String>> = emptyList(),
        body: ByteArray? = null,
        contentType: String = "application/json",
        idempotencyKey: String? = null,
        signedIn: Boolean = true,
        accept: String = "application/json",
    ): ByteArray {
        val connection = url(path, query).openConnection() as HttpURLConnection
        try {
            connection.requestMethod = method
            // A cached reply could show data after the athlete revoked a grant.
            connection.useCaches = false
            connection.instanceFollowRedirects = false
            connection.setRequestProperty("Accept", accept)
            if (signedIn) connection.setRequestProperty("Authorization", "Bearer ${accessToken()}")
            idempotencyKey?.let { connection.setRequestProperty("Idempotency-Key", it) }
            if (body != null) {
                connection.doOutput = true
                connection.setRequestProperty("Content-Type", contentType)
                connection.setFixedLengthStreamingMode(body.size)
                connection.outputStream.use { it.write(body) }
            }
            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else connection.errorStream
            val bytes = stream?.use { input -> ByteArrayOutputStream().also { input.copyTo(it) }.toByteArray() }
                ?: ByteArray(0)
            if (status !in 200..299) throw error(status, bytes)
            return bytes
        } finally {
            connection.disconnect()
        }
    }

    private fun error(status: Int, body: ByteArray): HostException {
        val text = body.decodeToString()
        return try {
            val detail = JSONObject(text).getJSONObject("error")
            HostException(status, detail.getString("code"), detail.getString("message"))
        } catch (notJson: org.json.JSONException) {
            HostException(status, null, text.trim().ifEmpty { "HTTP $status" })
        }
    }
}

internal fun ByteArray.text(): String = decodeToString()

/** `GET /v1/capabilities` from the host's JSON text. */
internal fun capabilitiesFromJson(text: String): Capabilities {
    val json = JSONObject(text)
    return Capabilities(json.getInt("api_version"), json.getString("athleticstandard_version"),
        json.getString("storage"), json.getString("operator_disclosure"), json.getBoolean("open_enrollment"),
        json.optJSONArray("categories")?.let { names -> names.strings().map { category(it) } },
        if (json.isNull("guardian_age")) null else json.getInt("guardian_age"),
        json.optJSONObject("connector")?.let { connector ->
            ConnectorCapabilities(connector.getString("mcp"), connector.getString("protected_resource"),
                connector.getString("links"), connector.getInt("link_protocol"), connector.getString("account"),
                connector.optStringOrNull("computer_client_id"))
        })
}

/** The generated category a stored name names. */
private fun category(name: String): Category =
    categoryFromName(name) ?: throw JSONException("$name is not a data category")

internal fun JSONArray.strings(): List<String> = List(length()) { getString(it) }

internal fun JSONObject.optStringOrNull(key: String): String? = if (isNull(key)) null else optString(key)
