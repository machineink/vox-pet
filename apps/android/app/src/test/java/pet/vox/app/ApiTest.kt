package pet.vox.app

import kotlinx.coroutines.test.runTest
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Before
import org.junit.Test
import uniffi.pet_core.Action
import uniffi.pet_core.ActionException
import uniffi.pet_core.Stage
import uniffi.pet_core.petAdopt
import uniffi.pet_core.speciesStarter

private const val T0 = 1_800_000_000_000L

/** A pet as the server sends it (see bins/vox-pet). */
fun petJson(serverTime: Long = T0, pet: Long? = null) = """
{"urn":"urn:vox:pet:p1","id":"p1","name":"Pip","name_state":"pending","species":"sprout","adopted_at":$T0,
 "server_time":$serverTime,
 "snapshot":{"stats":{"food":100000,"energy":100000,"hygiene":100000,"happiness":100000},"growth":0,"bond":0,
   "updated_at":$T0,"last_action":{"feed":null,"play":null,"clean":null,"rest":null,"pet":$pet},"neglected_since":null},
 "status":{"stats":{"food":100000,"energy":100000,"hygiene":100000,"happiness":100000},"stage":"egg","mood":"happy","bond":0}}
""".trimIndent()

class ApiTest {
    private val server = MockWebServer()

    @Before fun start() = server.start()

    @After fun stop() = server.close()

    private fun api() = Api(DevSession("urn:vox:user:u1"), OkHttpClient(), server.url("").toString().trimEnd('/'), ServerClock { T0 })

    @Test fun careActionsGoThroughPetApi() = runTest {
        server.enqueue(MockResponse.Builder().code(200).body(petJson(T0 + 5_000, pet = T0)).build())
        val a = api()
        val pet = a.act("p1", Action.PET)
        val req = server.takeRequest()
        assertEquals("/v1/pets/p1/actions", req.target)
        assertEquals("""{"action":"pet"}""", req.body!!.utf8())
        assertEquals("urn:vox:user:u1", req.headers["X-Dev-User"])
        assertEquals(T0, pet.snapshot.lastAction.pet)
        // The server's clock, plus half the (local, tiny) round trip.
        assertTrue(a.clock.now() - (T0 + 5_000) in 0..1_000)
    }

    @Test fun refusalsCarryThePet() = runTest {
        val body = """{"error":"action_refused","refused":{"reason":"cooldown","ready_at":${T0 + 300_000}},"pet":${petJson()}}"""
        server.enqueue(MockResponse.Builder().code(409).body(body).build())
        try {
            api().act("p1", Action.PET)
            fail()
        } catch (e: Refused) {
            assertEquals(T0 + 300_000, e.refusal.readyAt)
            assertEquals("p1", e.refusal.pet.id)
        }
    }

    @Test fun errorsAreRead() = runTest {
        server.enqueue(MockResponse.Builder().code(400).body("""{"error":"pet_limit","message":"three pets at most"}""").build())
        try {
            api().adopt("sprout", "Pip")
            fail()
        } catch (e: ApiError) {
            assertEquals("pet_limit", e.body?.error)
        }
    }

    @Test fun predictionUsesPetCore() {
        val species = speciesStarter("sprout")
        val egg = CareState(uniffi.pet_api.decodePetView(petJson()))
        assertEquals(Stage.EGG, egg.statusAt(species, T0).stage)
        assertTrue(egg.predict(species, Action.FEED, T0).exceptionOrNull() is ActionException.NotAvailable)
        val petted = egg.predict(species, Action.PET, T0).getOrThrow()
        assertEquals(5 * 60_000L, petted.waitFor(species, Action.PET, T0))
        assertEquals(petAdopt(T0).stats, egg.confirmed.snapshot.stats)
    }
}
