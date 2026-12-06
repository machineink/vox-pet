package pet.vox.app

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient
import uniffi.pet_api.PetView
import uniffi.pet_core.Action
import uniffi.pet_core.ActionException
import uniffi.pet_core.Species

/** What the app shows. */
sealed interface Screen {
    data object Loading : Screen

    data class SignIn(val error: String? = null, val busy: Boolean = false) : Screen

    data class Home(
        val user: String,
        val species: List<Species>,
        val pets: List<CareState>,
        val selected: String? = null,
        val note: String? = null,
    ) : Screen {
        val pet: CareState? get() = pets.firstOrNull { it.confirmed.id == selected } ?: pets.firstOrNull()

        fun speciesOf(p: PetView): Species? = species.firstOrNull { it.id == p.species }
    }
}

class AppModel(app: Application) : AndroidViewModel(app) {
    private val http = OkHttpClient()
    private val vault = TokenVault(app)
    private val prefs = app.getSharedPreferences("sign-in", 0)
    private var api: Api? = null
    private var session: Session? = null

    private val _screen = MutableStateFlow<Screen>(Screen.Loading)
    val screen: StateFlow<Screen> = _screen.asStateFlow()

    /** Server time now, for animation between requests. */
    fun now(): Long = api?.clock?.now() ?: System.currentTimeMillis()

    init {
        viewModelScope.launch {
            val restored = runCatching { DirectorySession.restore(vault, http) }
            restored.getOrNull()?.let { return@launch start(it, API) }
            _screen.value = Screen.SignIn(restored.exceptionOrNull()?.let { "Can't reach vox.directory. ${it.message}" })
        }
    }

    /** The browser URL for signing in. The answer comes back to [finishSignIn]. */
    fun beginSignIn(): String {
        val pending = DirectorySession.begin()
        prefs.edit().putString("verifier", pending.verifier).putString("state", pending.state).apply()
        _screen.value = Screen.SignIn(busy = true)
        return pending.url
    }

    fun finishSignIn(params: Map<String, String?>) {
        val verifier = prefs.getString("verifier", null)
        val state = prefs.getString("state", null)
        prefs.edit().clear().apply()
        val pending = if (verifier != null && state != null) PendingSignIn(verifier, state, "") else null
        viewModelScope.launch {
            runCatching { DirectorySession.complete(params, pending, vault, http) }
                .onSuccess { start(it, API) }
                .onFailure { _screen.value = Screen.SignIn(it.message) }
        }
    }

    /** Debug builds only: sign in to a local `--dev-auth` server. */
    fun devSignIn(id: String) {
        val dev = DevSession.of(id) ?: return run { _screen.value = Screen.SignIn("Use letters, digits, - and _.") }
        viewModelScope.launch { start(dev, BuildConfig.DEV_API) }
    }

    private suspend fun start(s: Session, base: String) {
        session = s
        val a = Api(s, http, base).also { api = it }
        _screen.value = Screen.Loading
        runCatching { Screen.Home(s.user, a.species().species, a.pets().pets.map { CareState(it) }) }
            .onSuccess { _screen.value = it }
            .onFailure { failed(it) }
    }

    fun select(id: String) = home { it.copy(selected = id, note = null) }

    fun adopt(species: String, name: String) {
        val a = api ?: return
        viewModelScope.launch {
            runCatching { a.adopt(species, name) }
                .onSuccess { p -> home { it.copy(pets = it.pets + CareState(p), selected = p.id, note = null) } }
                .onFailure { failed(it) }
        }
    }

    fun act(action: Action) {
        val a = api ?: return
        val h = _screen.value as? Screen.Home ?: return
        val care = h.pet ?: return
        val species = h.speciesOf(care.confirmed) ?: return
        val predicted = care.predict(species, action, now()).getOrElse { e ->
            return home { it.copy(note = (e as? ActionException)?.words() ?: "Not now.") }
        }
        replace(predicted)
        viewModelScope.launch {
            val answer = try {
                a.act(care.confirmed.id, action)
            } catch (e: Refused) {
                e.refusal.pet.also { home { h2 -> h2.copy(note = e.refusal.message) } }
            } catch (e: Exception) {
                replace(care)
                return@launch failed(e)
            }
            replace(CareState(answer))
        }
    }

    private fun replace(c: CareState) = home { h ->
        h.copy(pets = h.pets.map { if (it.confirmed.id == c.confirmed.id) c else it })
    }

    fun signOut() {
        val s = session
        session = null
        api = null
        _screen.value = Screen.SignIn()
        viewModelScope.launch { s?.signOut() }
    }

    /** Deletes the person's vox.pet data, then signs out. */
    fun deleteData() {
        val a = api ?: return
        viewModelScope.launch {
            runCatching { a.deleteMe() }.onSuccess { signOut() }.onFailure { failed(it) }
        }
    }

    private fun failed(e: Throwable) {
        if (e is SignedOut || (e is ApiError && e.status == 401)) {
            session = null
            api = null
            _screen.value = Screen.SignIn("Signed out. Sign in again.")
        } else {
            home { it.copy(note = e.message ?: "Something went wrong.") }
            if (_screen.value !is Screen.Home) _screen.value = Screen.SignIn(e.message)
        }
    }

    private fun home(f: (Screen.Home) -> Screen.Home) = _screen.update { if (it is Screen.Home) f(it) else it }
}
