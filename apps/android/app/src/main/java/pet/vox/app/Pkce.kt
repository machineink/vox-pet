package pet.vox.app

import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64

/** OAuth PKCE (RFC 7636) and state values. */
object Pkce {
    private val random = SecureRandom()
    private val b64 = Base64.getUrlEncoder().withoutPadding()

    /** A random base64url string from `bytes` random bytes. */
    fun randomString(bytes: Int): String = ByteArray(bytes).also(random::nextBytes).let(b64::encodeToString)

    /** The S256 challenge for `verifier`. */
    fun challenge(verifier: String): String =
        b64.encodeToString(MessageDigest.getInstance("SHA-256").digest(verifier.toByteArray(Charsets.US_ASCII)))
}
