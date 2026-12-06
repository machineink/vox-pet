package pet.vox.app

import java.util.Base64
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test

class MemoryStore(var token: String? = null) : TokenStore {
    override fun load() = token

    override fun save(token: String?) {
        this.token = token
    }
}

fun jwt(sub: String): String {
    val b64 = Base64.getUrlEncoder().withoutPadding()
    return "e30." + b64.encodeToString("""{"sub":"$sub"}""".toByteArray()) + ".sig"
}

fun tokens(n: Int, expiresIn: Int = 600) =
    MockResponse.Builder().code(200)
        .body("""{"access_token":"${jwt("urn:vox:user:u1")}","refresh_token":"r$n","expires_in":$expiresIn,"token_type":"Bearer"}""")
        .build()

private fun form(body: String) = body.split('&').associate {
    val (k, v) = it.split('=', limit = 2)
    java.net.URLDecoder.decode(k, "UTF-8") to java.net.URLDecoder.decode(v, "UTF-8")
}

class SessionTest {
    private val server = MockWebServer()
    private val http = OkHttpClient()
    private lateinit var config: DirectoryConfig

    @Before fun start() {
        server.start()
        config = DirectoryConfig(issuer = server.url("").toString().trimEnd('/'))
    }

    @After fun stop() = server.close()

    @Test fun pkceChallengeIsS256() {
        // computed with Python hashlib, same pair as apps/web/src/session.test.ts
        assertEquals("8ymyN2Nr7EQSOHIS9Ssi7v5OvCGAU6y-RMAzkdtHmJQ", Pkce.challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r7W5gFuKXmTYKE"))
    }

    @Test fun signInRefreshAndSignOut() = runTest {
        val pending = DirectorySession.begin(config)
        val q = pending.url.toHttpUrl()
        assertEquals("vox-pet", q.queryParameter("client_id"))
        assertEquals("pet.vox:/oauth/callback", q.queryParameter("redirect_uri"))
        assertEquals("https://vox.pet/v1", q.queryParameter("resource"))
        assertEquals(Pkce.challenge(pending.verifier), q.queryParameter("code_challenge"))

        var now = 1_000_000L
        val store = MemoryStore()
        server.enqueue(tokens(1))
        val s = DirectorySession.complete(mapOf("code" to "c1", "state" to pending.state), pending, store, http, config) { now }
        val sent = form(server.takeRequest().body!!.utf8())
        assertEquals(mapOf("grant_type" to "authorization_code", "code" to "c1", "redirect_uri" to config.redirectUri,
            "code_verifier" to pending.verifier, "client_id" to "vox-pet", "resource" to "https://vox.pet/v1"), sent)
        assertEquals("urn:vox:user:u1", s.user)
        assertEquals("r1", store.token)

        // Fresh token: no request. Near expiry: one refresh, and the new refresh token is kept.
        assertTrue(s.headers()["Authorization"]!!.startsWith("Bearer "))
        now += 600_000
        server.enqueue(tokens(2))
        s.headers()
        assertEquals("r1", form(server.takeRequest().body!!.utf8())["refresh_token"])
        assertEquals("r2", store.token)

        server.enqueue(MockResponse.Builder().code(200).build())
        s.signOut()
        assertEquals("r2", form(server.takeRequest().body!!.utf8())["token"])
        assertNull(store.token)
    }

    @Test fun staleStateIsRefused() = runTest {
        val pending = DirectorySession.begin(config)
        try {
            DirectorySession.complete(mapOf("code" to "c", "state" to "other"), pending, MemoryStore(), http, config)
            fail()
        } catch (_: SignedOut) {
        }
        assertEquals(0, server.requestCount)
    }

    @Test fun spentRefreshTokenSignsOut() = runTest {
        val store = MemoryStore("old")
        server.enqueue(MockResponse.Builder().code(400).body("""{"error":"invalid_grant"}""").build())
        assertNull(DirectorySession.restore(store, http, config))
        assertNull(store.token)
    }

    @Test fun offlineKeepsTheRefreshToken() = runTest {
        val store = MemoryStore("keep")
        server.enqueue(MockResponse.Builder().code(503).build())
        try {
            DirectorySession.restore(store, http, config)
            fail()
        } catch (_: java.io.IOException) {
        }
        assertEquals("keep", store.token)
    }

    @Test fun devIdsAreChecked() {
        assertEquals("urn:vox:user:ada", DevSession.of(" ada ")?.user)
        assertNull(DevSession.of("a b"))
    }

    @Test fun clockFollowsTheServer() {
        var local = 1_000L
        val c = ServerClock { local }
        c.observe(serverTime = 11_000, rtt = 200)
        // Stamped halfway through the round trip.
        assertEquals(11_100L, c.now())
        local += 500
        assertEquals(11_600L, c.now())
    }
}
