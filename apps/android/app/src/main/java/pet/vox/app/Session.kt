package pet.vox.app

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.FormBody
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import org.json.JSONObject

/** Who is signed in, and the header that proves it. */
interface Session {
    val user: String

    /** Request headers for the vox.pet API. */
    suspend fun headers(): Map<String, String>

    suspend fun signOut()
}

/** A sign-in that ended: the person must sign in again. */
class SignedOut(message: String) : Exception(message)

/** Where the refresh token is kept between launches. */
interface TokenStore {
    fun load(): String?

    fun save(token: String?)
}

/** A sign-in that has gone to the browser and not come back yet. */
data class PendingSignIn(val verifier: String, val state: String, val url: String)

private data class Tokens(val access: String, val expiresAt: Long, val refresh: String, val user: String)

/** Refresh this long before the access token expires. */
private const val EARLY_MS = 30_000L

/**
 * Signed in through vox.directory with OAuth 2.1 (authorization code + PKCE).
 * Same flow as apps/web/src/session.ts, with the app's own redirect.
 */
class DirectorySession private constructor(
    private var tokens: Tokens,
    private val config: DirectoryConfig,
    private val store: TokenStore,
    private val http: OkHttpClient,
    private val now: () -> Long,
) : Session {
    private val lock = Mutex()

    override val user: String get() = tokens.user

    override suspend fun headers(): Map<String, String> {
        val t = lock.withLock {
            if (now() >= tokens.expiresAt - EARLY_MS) {
                try {
                    tokens = tokenRequest(config, http, now, mapOf("grant_type" to "refresh_token", "refresh_token" to tokens.refresh))
                    store.save(tokens.refresh)
                } catch (e: SignedOut) {
                    store.save(null)
                    throw e
                }
            }
            tokens
        }
        return mapOf("Authorization" to "Bearer ${t.access}")
    }

    override suspend fun signOut() {
        store.save(null)
        // Best effort: the sign-in ends here either way.
        runCatching {
            val body = FormBody.Builder()
                .add("token", tokens.refresh)
                .add("token_type_hint", "refresh_token")
                .add("client_id", config.clientId)
                .build()
            withContext(Dispatchers.IO) {
                http.newCall(Request.Builder().url("${config.issuer}/api/oauth/revoke").post(body).build()).execute().close()
            }
        }
    }

    companion object {
        /** The URL to open in the browser, and what to keep until it comes back. */
        fun begin(config: DirectoryConfig = DirectoryConfig()): PendingSignIn {
            val verifier = Pkce.randomString(32)
            val state = Pkce.randomString(16)
            val url = "${config.issuer}/auth/oauth/authorize".toHttpUrl().newBuilder()
                .addQueryParameter("response_type", "code")
                .addQueryParameter("client_id", config.clientId)
                .addQueryParameter("redirect_uri", config.redirectUri)
                .addQueryParameter("scope", config.scope)
                .addQueryParameter("resource", config.resource)
                .addQueryParameter("state", state)
                .addQueryParameter("code_challenge", Pkce.challenge(verifier))
                .addQueryParameter("code_challenge_method", "S256")
                .build()
            return PendingSignIn(verifier, state, url.toString())
        }

        /** Finishes a sign-in from the redirect (`pet.vox:/oauth/callback?code=…&state=…`). */
        suspend fun complete(
            params: Map<String, String?>,
            pending: PendingSignIn?,
            store: TokenStore,
            http: OkHttpClient,
            config: DirectoryConfig = DirectoryConfig(),
            now: () -> Long = System::currentTimeMillis,
        ): DirectorySession {
            params["error"]?.let { throw SignedOut(params["error_description"] ?: it) }
            val code = params["code"]
            if (code == null || pending == null || params["state"] != pending.state) {
                throw SignedOut("this sign-in link is stale; sign in again")
            }
            val tokens = tokenRequest(
                config, http, now,
                mapOf(
                    "grant_type" to "authorization_code",
                    "code" to code,
                    "redirect_uri" to config.redirectUri,
                    "code_verifier" to pending.verifier,
                ),
            )
            store.save(tokens.refresh)
            return DirectorySession(tokens, config, store, http, now)
        }

        /** Signs in again from a kept refresh token, if there is one. */
        suspend fun restore(
            store: TokenStore,
            http: OkHttpClient,
            config: DirectoryConfig = DirectoryConfig(),
            now: () -> Long = System::currentTimeMillis,
        ): DirectorySession? {
            val refresh = store.load() ?: return null
            return try {
                val tokens = tokenRequest(config, http, now, mapOf("grant_type" to "refresh_token", "refresh_token" to refresh))
                store.save(tokens.refresh)
                DirectorySession(tokens, config, store, http, now)
            } catch (e: SignedOut) {
                store.save(null)
                null
            }
            // Other errors (offline, directory down) keep the token for the next try.
        }
    }
}

private suspend fun tokenRequest(
    config: DirectoryConfig,
    http: OkHttpClient,
    now: () -> Long,
    params: Map<String, String>,
): Tokens = withContext(Dispatchers.IO) {
    val form = FormBody.Builder()
    (params + mapOf("client_id" to config.clientId, "resource" to config.resource)).forEach { (k, v) -> form.add(k, v) }
    val request = Request.Builder().url("${config.issuer}/api/oauth/token").post(form.build()).build()
    http.newCall(request).execute().use { res ->
        val data = runCatching { JSONObject(res.body.string()) }.getOrDefault(JSONObject())
        if (!res.isSuccessful) {
            // invalid_grant: the code or refresh token is spent, expired or revoked
            if (res.code == 400 || res.code == 401) {
                throw SignedOut(data.optString("error_description").ifEmpty { data.optString("error", "signed out") })
            }
            throw java.io.IOException("vox.directory answered ${res.code}")
        }
        val access = data.optString("access_token")
        val refresh = data.optString("refresh_token")
        val expiresIn = data.optLong("expires_in", -1)
        if (access.isEmpty() || refresh.isEmpty() || expiresIn < 0) throw java.io.IOException("vox.directory sent an odd token answer")
        Tokens(access, now() + expiresIn * 1000, refresh, subject(access))
    }
}

/** The token's `sub`, read without checking (the API checks; this is for display). */
internal fun subject(jwt: String): String {
    val sub = runCatching {
        val payload = jwt.split('.')[1]
        JSONObject(String(java.util.Base64.getUrlDecoder().decode(payload))).optString("sub")
    }.getOrDefault("")
    if (!sub.startsWith("urn:vox:user:")) throw java.io.IOException("the token names no user")
    return sub
}

/** Development sign-in against a local `--dev-auth` server: trusts a header. */
class DevSession(override val user: String) : Session {
    companion object {
        /** A dev session for a short id, or null if the id has odd characters. */
        fun of(id: String): DevSession? {
            val clean = id.trim().removePrefix("urn:vox:user:")
            return if (Regex("^[A-Za-z0-9_-]{1,64}$").matches(clean)) DevSession("urn:vox:user:$clean") else null
        }
    }

    override suspend fun headers() = mapOf("X-Dev-User" to user)

    override suspend fun signOut() {}
}
