package pet.vox.app

import uniffi.pet_api.PetView
import uniffi.pet_core.Action
import uniffi.pet_core.ActionException
import uniffi.pet_core.Pet
import uniffi.pet_core.Species
import uniffi.pet_core.Status
import uniffi.pet_core.petApply
import uniffi.pet_core.petReadyAt
import uniffi.pet_core.petStatus

/**
 * Predict, then confirm. A care action is applied locally with pet-core at
 * server time so the pet reacts at once; the server's answer then replaces the
 * prediction, whether it agrees or not. Same rule as apps/web/src/care.ts.
 */
data class CareState(
    /** The last pet the server confirmed. */
    val confirmed: PetView,
    /** A local prediction waiting for the server, if any. */
    val predicted: Pet? = null,
) {
    /** The snapshot to show: the prediction while one is pending. */
    val shown: Pet get() = predicted ?: confirmed.snapshot

    /** The pet as it is at `now` (server time). */
    fun statusAt(species: Species, now: Long): Status = petStatus(shown, species, now)

    /** Milliseconds until `action` is ready, or 0. */
    fun waitFor(species: Species, action: Action, now: Long): Long =
        petReadyAt(shown, species, action)?.let { maxOf(0, it - now) } ?: 0

    /** Applies `action` locally, or says why pet-core refuses. */
    fun predict(species: Species, action: Action, now: Long): Result<CareState> =
        try {
            Result.success(copy(predicted = petApply(shown, species, action, now)))
        } catch (e: ActionException) {
            Result.failure(e)
        }
}

/** Words for a refusal from pet-core. */
fun ActionException.words(): String = when (this) {
    is ActionException.Cooldown -> "Not yet."
    is ActionException.NotAvailable -> "Not at this stage."
    is ActionException.BeforeSnapshot -> "Your clock is behind; try again."
}
