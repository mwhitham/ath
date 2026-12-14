package ai.athleticstandard.host

import android.app.Activity
import android.content.Context
import android.net.Uri
import android.os.Bundle
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.browser.customtabs.CustomTabsIntent
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.security.KeyStore
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * What an app registers with its sign-in provider, such as a WorkOS public OAuth
 * application (D330, https://ath.fit/docs/developers/host/sign-in-with-workos).
 *
 * [redirectUri] must be registered exactly, and the app's manifest must route it to
 * [SignInRedirectActivity]; see the mobile README.
 */
data class HostSignInConfiguration(
    val hostUrl: String,
    val clientId: String,
    val redirectUri: String,
    val scopes: List<String> = listOf("openid", "profile", "email", "offline_access"),
    val loginHint: String? = null,
)

/** The tokens of one signed-in person for one host and app. Never put them in an athlete file. */
data class HostTokens(
    val accessToken: String,
    val refreshToken: String?,
    val expiresAtMillis: Long,
    val tokenEndpoint: String,
    val resource: String,
    val clientId: String,
) {
    fun toJson(): String = JSONObject()
        .put("access_token", accessToken)
        .put("refresh_token", refreshToken ?: JSONObject.NULL)
        .put("expires_at_millis", expiresAtMillis)
        .put("token_endpoint", tokenEndpoint)
        .put("resource", resource)
        .put("client_id", clientId)
        .toString()

    companion object {
        fun fromJson(text: String): HostTokens {
            val json = JSONObject(text)
            return HostTokens(json.getString("access_token"), json.optStringOrNull("refresh_token"),
                json.getLong("expires_at_millis"), json.getString("token_endpoint"), json.getString("resource"),
                json.getString("client_id"))
        }
    }
}

/** Where [HostSignIn] keeps tokens. */
interface HostTokenStore {
    fun load(): HostTokens?
    fun save(tokens: HostTokens)
    fun clear()
}

/** Tokens in memory only, for tests and for apps that sign in each time. */
class MemoryTokenStore(@Volatile private var tokens: HostTokens? = null) : HostTokenStore {
    override fun load() = tokens
    override fun save(tokens: HostTokens) { this.tokens = tokens }
    override fun clear() { tokens = null }
}

/**
 * Tokens in a private file of the app, encrypted with an AES key that the Android
 * Keystore holds and never releases. The file is in `noBackupFilesDir`, so backups do
 * not carry it.
 */
class KeystoreTokenStore(context: Context, private val name: String = "athleticstandard-host") : HostTokenStore {
    private val file = File(context.noBackupFilesDir, "$name.tokens")
    private val alias = "ai.athleticstandard.host.$name"

    private fun key(): SecretKey {
        val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
        (store.getKey(alias, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
        generator.init(
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    @Synchronized
    override fun load(): HostTokens? {
        if (!file.exists()) return null
        val bytes = file.readBytes()
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, bytes, 0, 12))
        return HostTokens.fromJson(cipher.doFinal(bytes, 12, bytes.size - 12).decodeToString())
    }

    @Synchronized
    override fun save(tokens: HostTokens) {
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val sealed = cipher.iv + cipher.doFinal(tokens.toJson().toByteArray())
        val temporary = File(file.parentFile, "$name.tokens.new")
        temporary.writeBytes(sealed)
        if (!temporary.renameTo(file)) throw java.io.IOException("cannot replace ${file.path}")
    }

    @Synchronized
    override fun clear() {
        file.delete()
    }
}

/** Opens the provider's sign-in page and returns the callback the provider redirected to. */
interface AuthorizationBrowser {
    /** Blocks until the callback arrives. Call it away from the main thread. */
    fun authorize(url: String, redirectUri: String): String
}

/** Why sign-in did not finish. */
sealed class HostSignInException(message: String) : Exception(message) {
    /** The person closed the sign-in page, or the provider answered `access_denied`. */
    class Cancelled : HostSignInException("sign-in was cancelled")
    class DiscoveryFailed(detail: String) : HostSignInException(detail)
    /** The callback is not the registered callback address. */
    class CallbackMismatch : HostSignInException("the callback is not the registered address")
    /** The callback belongs to another sign-in: its `state` is not the one sent. */
    class StateMismatch : HostSignInException("the callback belongs to another sign-in")
    class ProviderError(val code: String, val description: String?) :
        HostSignInException("$code${description?.let { ": $it" } ?: ""}")
    /** Nobody is signed in, or the provider no longer accepts the refresh token. */
    class SignInRequired : HostSignInException("sign in again")
}

/**
 * The system browser in a Custom Tab (RFC 8252). The callback reaches
 * [SignInRedirectActivity], which the app routes its redirect address to. The app
 * never sees the password. If the person closes the tab, call [cancelPendingSignIn]
 * from the activity's `onResume`, or the wait ends after [timeoutMillis].
 */
class CustomTabsBrowser(
    private val activity: Activity,
    private val timeoutMillis: Long = 10 * 60 * 1000,
) : AuthorizationBrowser {
    override fun authorize(url: String, redirectUri: String): String {
        val pending = SignInRedirects.expect()
        activity.runOnUiThread { CustomTabsIntent.Builder().build().launchUrl(activity, Uri.parse(url)) }
        return pending.await(timeoutMillis) ?: throw HostSignInException.Cancelled()
    }

    companion object {
        /** End a sign-in whose tab the person closed. */
        @JvmStatic
        fun cancelPendingSignIn() = SignInRedirects.cancel()
    }
}

internal object SignInRedirects {
    class Pending {
        val latch = CountDownLatch(1)
        val callback = AtomicReference<String?>()

        fun await(timeoutMillis: Long): String? {
            latch.await(timeoutMillis, TimeUnit.MILLISECONDS)
            return callback.get()
        }
    }

    private val current = AtomicReference<Pending?>()

    fun expect(): Pending = Pending().also { current.getAndSet(it)?.latch?.countDown() }

    fun deliver(callback: String) {
        current.getAndSet(null)?.let {
            it.callback.set(callback)
            it.latch.countDown()
        }
    }

    fun cancel() {
        current.getAndSet(null)?.latch?.countDown()
    }
}

/**
 * Receives the sign-in callback and hands it to the waiting [CustomTabsBrowser]. Declare
 * it in the app's manifest with an intent filter for the app's redirect address.
 */
class SignInRedirectActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        intent?.data?.let { SignInRedirects.deliver(it.toString()) }
        finish()
    }
}

/**
 * Browser sign-in for `ath-host` with the authorization code flow and S256 PKCE (RFC
 * 8252, RFC 7636), and a token for the host's resource (RFC 8707) (D330).
 *
 * [signIn] reads the host's protected-resource metadata and the provider's discovery
 * document, opens the provider in the browser, checks that the callback carries this
 * sign-in's `state`, and exchanges the code. [accessToken] refreshes the token when it
 * is about to expire. [client] makes a [HostClient] that uses it. Every call does
 * network work on the calling thread. Local files need none of this.
 */
class HostSignIn(
    val configuration: HostSignInConfiguration,
    private val store: HostTokenStore,
    private val refreshMarginMillis: Long = 60_000,
) {
    private val lock = Any()

    fun isSignedIn(): Boolean = store.load() != null

    fun client(): HostClient = HostClient(configuration.hostUrl) { accessToken() }

    /** Sign in through [browser]. Replaces any stored tokens. */
    fun signIn(browser: AuthorizationBrowser) {
        val resource = HostClient(configuration.hostUrl) { "" }.protectedResource()
        val issuer = resource.authorizationServers.firstOrNull()
            ?: throw HostSignInException.DiscoveryFailed("the host names no sign-in provider")
        val provider = discover(issuer)
        if (provider.getString("issuer") != issuer) {
            throw HostSignInException.DiscoveryFailed("the provider's issuer is not $issuer")
        }
        val verifier = random(32)
        val state = random(16)
        val authorization = Uri.parse(provider.getString("authorization_endpoint")).buildUpon()
            .appendQueryParameter("response_type", "code")
            .appendQueryParameter("client_id", configuration.clientId)
            .appendQueryParameter("redirect_uri", configuration.redirectUri)
            .appendQueryParameter("scope", configuration.scopes.joinToString(" "))
            .appendQueryParameter("state", state)
            .appendQueryParameter("code_challenge", challenge(verifier))
            .appendQueryParameter("code_challenge_method", "S256")
            .appendQueryParameter("resource", resource.resource)
            .apply { configuration.loginHint?.let { appendQueryParameter("login_hint", it) } }
            .build()
        val callback = browser.authorize(authorization.toString(), configuration.redirectUri)
        val code = code(callback, configuration.redirectUri, state)
        store.save(
            tokenRequest(
                provider.getString("token_endpoint"),
                resource.resource,
                mapOf(
                    "grant_type" to "authorization_code",
                    "code" to code,
                    "redirect_uri" to configuration.redirectUri,
                    "client_id" to configuration.clientId,
                    "code_verifier" to verifier,
                    "resource" to resource.resource,
                ),
                null,
            ),
        )
    }

    /** A current access token, refreshed when it is about to expire. */
    fun accessToken(): String = synchronized(lock) {
        val tokens = store.load() ?: throw HostSignInException.SignInRequired()
        if (tokens.expiresAtMillis - System.currentTimeMillis() > refreshMarginMillis) return tokens.accessToken
        val refreshToken = tokens.refreshToken ?: run {
            store.clear()
            throw HostSignInException.SignInRequired()
        }
        val fresh = try {
            tokenRequest(
                tokens.tokenEndpoint,
                tokens.resource,
                mapOf(
                    "grant_type" to "refresh_token",
                    "refresh_token" to refreshToken,
                    "client_id" to tokens.clientId,
                    "resource" to tokens.resource,
                ),
                refreshToken,
            )
        } catch (refused: HostSignInException.ProviderError) {
            if (refused.code != "invalid_grant") throw refused
            store.clear()
            throw HostSignInException.SignInRequired()
        }
        store.save(fresh)
        fresh.accessToken
    }

    /** Forget the stored tokens. Local files are not touched. */
    fun signOut() = store.clear()

    private fun discover(issuer: String): JSONObject {
        for (document in listOf("openid-configuration", "oauth-authorization-server")) {
            val connection = URL("${issuer.trimEnd('/')}/.well-known/$document").openConnection() as HttpURLConnection
            try {
                connection.useCaches = false
                if (connection.responseCode == 200) {
                    return JSONObject(connection.inputStream.use { it.readBytes() }.decodeToString())
                }
            } catch (unreadable: Exception) {
                continue
            } finally {
                connection.disconnect()
            }
        }
        throw HostSignInException.DiscoveryFailed("no discovery document at $issuer")
    }

    private fun tokenRequest(
        endpoint: String,
        resource: String,
        fields: Map<String, String>,
        previousRefreshToken: String?,
    ): HostTokens {
        val body = fields.toSortedMap().entries.joinToString("&") { "${Uri.encode(it.key)}=${Uri.encode(it.value)}" }
            .toByteArray()
        val connection = URL(endpoint).openConnection() as HttpURLConnection
        val reply = try {
            connection.requestMethod = "POST"
            connection.useCaches = false
            connection.doOutput = true
            connection.setRequestProperty("Content-Type", "application/x-www-form-urlencoded")
            connection.setRequestProperty("Accept", "application/json")
            connection.outputStream.use { it.write(body) }
            val stream = if (connection.responseCode in 200..299) connection.inputStream else connection.errorStream
            JSONObject(stream.use { it.readBytes() }.decodeToString())
        } finally {
            connection.disconnect()
        }
        reply.optStringOrNull("error")?.let {
            throw HostSignInException.ProviderError(it, reply.optStringOrNull("error_description"))
        }
        val access = reply.optStringOrNull("access_token")
            ?: throw HostSignInException.ProviderError("invalid_response", "no access_token")
        val expiresIn = if (reply.has("expires_in")) reply.getLong("expires_in") else 300L
        return HostTokens(access, reply.optStringOrNull("refresh_token") ?: previousRefreshToken,
            System.currentTimeMillis() + expiresIn * 1000, endpoint, resource, configuration.clientId)
    }

    companion object {
        /** The code from a callback, after checking its address and `state`. */
        internal fun code(callback: String, redirectUri: String, state: String): String {
            val received = Uri.parse(callback)
            val expected = Uri.parse(redirectUri)
            val trim = { path: String? -> (path ?: "").trimEnd('/') }
            if (!received.scheme.equals(expected.scheme, ignoreCase = true) ||
                (received.host ?: "") != (expected.host ?: "") || trim(received.path) != trim(expected.path)
            ) {
                throw HostSignInException.CallbackMismatch()
            }
            if (received.getQueryParameter("state") != state) throw HostSignInException.StateMismatch()
            received.getQueryParameter("error")?.let {
                if (it == "access_denied") throw HostSignInException.Cancelled()
                throw HostSignInException.ProviderError(it, received.getQueryParameter("error_description"))
            }
            return received.getQueryParameter("code")?.takeIf { it.isNotEmpty() }
                ?: throw HostSignInException.ProviderError("invalid_response", "the callback has no code")
        }

        internal fun challenge(verifier: String): String = base64Url(
            MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray(Charsets.US_ASCII)),
        )

        private fun random(bytes: Int): String = base64Url(ByteArray(bytes).also { SecureRandom().nextBytes(it) })

        private fun base64Url(bytes: ByteArray): String =
            Base64.encodeToString(bytes, Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP)
    }
}
