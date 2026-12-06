package pet.vox.app

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import uniffi.pet_api.Act
import uniffi.pet_api.Adopt
import uniffi.pet_api.ErrorBody
import uniffi.pet_api.PetList
import uniffi.pet_api.PetView
import uniffi.pet_api.Refusal
import uniffi.pet_api.SpeciesList
import uniffi.pet_api.decodeErrorBody
import uniffi.pet_api.decodePetList
import uniffi.pet_api.decodePetView
import uniffi.pet_api.decodeRefusal
import uniffi.pet_api.decodeSpeciesList
import uniffi.pet_api.encodeAct
import uniffi.pet_api.encodeAdopt
import uniffi.pet_core.Action

/** An error answer from the API. `raw` is its body as sent. */
class ApiError(val status: Int, val body: ErrorBody?, val raw: String) :
    Exception(body?.message ?: "vox.pet answered $status")

/** A refused care action. It carries the pet as the server has it. */
class Refused(val refusal: Refusal) : Exception(refusal.message)

private val JSON = "application/json".toMediaType()

private class Answer(val body: String, val rtt: Long)

/**
 * The vox.pet API. Bodies are read and written by pet-api's Rust types (the
 * same ones the server uses), so this file has no JSON of its own.
 */
class Api(
    private val session: Session,
    private val http: OkHttpClient,
    private val base: String = API,
    /** Server time, kept from every pet the server sends. */
    val clock: ServerClock = ServerClock(),
) {
    suspend fun species(): SpeciesList = decodeSpeciesList(call("GET", "/v1/species").body)

    suspend fun pets(): PetList {
        val a = call("GET", "/v1/pets")
        return decodePetList(a.body).also { list -> list.pets.firstOrNull()?.let { clock.observe(it.serverTime, a.rtt) } }
    }

    suspend fun adopt(species: String, name: String): PetView = pet(call("POST", "/v1/pets", encodeAdopt(Adopt(species, name))))

    /** Does a care action. Throws [Refused] when pet-core on the server says no. */
    suspend fun act(id: String, action: Action): PetView {
        val a = try {
            call("POST", "/v1/pets/$id/actions", encodeAct(Act(action)))
        } catch (e: ApiError) {
            val refusal = if (e.status == 409) runCatching { decodeRefusal(e.raw) }.getOrNull() else null
            if (refusal != null) {
                clock.observe(refusal.pet.serverTime)
                throw Refused(refusal)
            }
            throw e
        }
        return pet(a)
    }

    /** Deletes everything vox.pet keeps about the signed-in person. */
    suspend fun deleteMe() {
        call("DELETE", "/v1/me")
    }

    private fun pet(a: Answer): PetView = decodePetView(a.body).also { clock.observe(it.serverTime, a.rtt) }

    private suspend fun call(method: String, path: String, body: String? = null): Answer {
        val headers = session.headers()
        return withContext(Dispatchers.IO) {
            val request = Request.Builder()
                .url(base + path)
                .method(method, body?.toRequestBody(JSON))
                .apply { headers.forEach { (k, v) -> header(k, v) } }
                .build()
            val sent = System.currentTimeMillis()
            http.newCall(request).execute().use { res ->
                val text = res.body.string()
                if (!res.isSuccessful) throw ApiError(res.code, runCatching { decodeErrorBody(text) }.getOrNull(), text)
                Answer(text, System.currentTimeMillis() - sent)
            }
        }
    }
}
