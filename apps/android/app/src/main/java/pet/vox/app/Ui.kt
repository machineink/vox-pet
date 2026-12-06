package pet.vox.app

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import kotlinx.coroutines.delay
import uniffi.pet_api.NameException
import uniffi.pet_api.petNameCheck
import uniffi.pet_core.Action
import uniffi.pet_core.Mood
import uniffi.pet_core.Stage
import uniffi.pet_core.Status

@Composable
fun VoxPetTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme(), content = content)
}

@Composable
fun App(model: AppModel, signIn: () -> Unit) {
    val screen by model.screen.collectAsStateWithLifecycle()
    Surface(Modifier.fillMaxSize()) {
        Column(Modifier.safeDrawingPadding().padding(16.dp)) {
            when (val s = screen) {
                Screen.Loading -> Centered { CircularProgressIndicator() }
                is Screen.SignIn -> SignIn(s, signIn, model::devSignIn)
                is Screen.Home -> Home(s, model)
            }
        }
    }
}

@Composable
private fun Centered(content: @Composable () -> Unit) =
    Column(Modifier.fillMaxSize(), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) { content() }

@Composable
private fun SignIn(s: Screen.SignIn, signIn: () -> Unit, devSignIn: (String) -> Unit) = Centered {
    Text("vox.pet", style = MaterialTheme.typography.displaySmall)
    Spacer(Modifier.height(24.dp))
    Button(onClick = signIn, enabled = !s.busy) { Text("Sign in with vox.directory") }
    s.error?.let {
        Spacer(Modifier.height(12.dp))
        Text(it, color = MaterialTheme.colorScheme.error)
    }
    if (BuildConfig.DEV_API.isNotEmpty()) {
        var id by remember { mutableStateOf("") }
        Spacer(Modifier.height(32.dp))
        Text("Development sign-in (${BuildConfig.DEV_API})", style = MaterialTheme.typography.labelMedium)
        OutlinedTextField(id, { id = it }, label = { Text("User id") }, singleLine = true)
        TextButton(onClick = { devSignIn(id) }) { Text("Sign in as $id") }
    }
}

@Composable
private fun Home(h: Screen.Home, model: AppModel) {
    var adopting by remember { mutableStateOf(h.pets.isEmpty()) }
    var deleting by remember { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text("vox.pet", style = MaterialTheme.typography.titleLarge, modifier = Modifier.weight(1f))
        TextButton(onClick = { menu = true }) { Text("Account") }
        DropdownMenu(menu, { menu = false }) {
            DropdownMenuItem({ Text(h.user) }, onClick = {}, enabled = false)
            DropdownMenuItem({ Text("Sign out") }, onClick = { menu = false; model.signOut() })
            DropdownMenuItem({ Text("Delete my vox.pet data") }, onClick = { menu = false; deleting = true })
        }
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        h.pets.forEach { c ->
            FilterChip(c.confirmed.id == h.pet?.confirmed?.id, { model.select(c.confirmed.id) }, { Text(c.confirmed.name) })
        }
        if (h.pets.size < 3) TextButton(onClick = { adopting = true }) { Text("Adopt") }
    }
    h.note?.let { Text(it, color = MaterialTheme.colorScheme.secondary) }
    val care = h.pet
    val species = care?.let { h.speciesOf(it.confirmed) }
    if (care != null && species != null) {
        // Re-read the pet each second; pet-core projects it to server time.
        var now by remember { mutableLongStateOf(model.now()) }
        LaunchedEffect(Unit) {
            while (true) {
                delay(1_000)
                now = model.now()
            }
        }
        val status = care.statusAt(species, now)
        Column(Modifier.verticalScroll(rememberScrollState())) {
            PetFigure(species.id, status, Modifier.fillMaxWidth().height(220.dp))
            Text("${care.confirmed.name} · ${status.stage.words()} · ${status.mood.words()}", style = MaterialTheme.typography.titleMedium)
            Stat("Food", status.stats.food)
            Stat("Energy", status.stats.energy)
            Stat("Hygiene", status.stats.hygiene)
            Stat("Happiness", status.stats.happiness)
            Spacer(Modifier.height(12.dp))
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(Action.FEED, Action.PLAY, Action.CLEAN, Action.REST, Action.PET).forEach { a ->
                    val wait = care.waitFor(species, a, now)
                    OutlinedButton(onClick = { model.act(a) }, enabled = wait == 0L) {
                        Text(if (wait == 0L) a.words() else "${a.words()} ${(wait + 999) / 1000}s")
                    }
                }
            }
        }
    }
    if (adopting) Adopt(h, onDone = { adopting = false }, adopt = model::adopt)
    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text("Delete your vox.pet data?") },
            text = { Text("Your pets and reminder settings are deleted for good. Your vox.directory account stays.") },
            confirmButton = { TextButton(onClick = { deleting = false; model.deleteData() }) { Text("Delete") } },
            dismissButton = { TextButton(onClick = { deleting = false }) { Text("Keep") } },
        )
    }
}

@Composable
private fun Adopt(h: Screen.Home, onDone: () -> Unit, adopt: (String, String) -> Unit) {
    var name by remember { mutableStateOf("") }
    var species by remember { mutableStateOf(h.species.firstOrNull()?.id ?: "") }
    val check = runCatching { petNameCheck(name) }
    AlertDialog(
        onDismissRequest = onDone,
        title = { Text("Adopt an egg") },
        text = {
            Column {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    h.species.forEach { s -> FilterChip(s.id == species, { species = s.id }, { Text(s.id) }) }
                }
                OutlinedTextField(
                    name, { name = it }, label = { Text("Name") }, singleLine = true,
                    supportingText = { if (name.isNotEmpty()) (check.exceptionOrNull() as? NameException.Invalid)?.let { Text(it.reason) } },
                )
            }
        },
        confirmButton = {
            TextButton(onClick = { adopt(species, check.getOrThrow()); onDone() }, enabled = check.isSuccess && species.isNotEmpty()) { Text("Adopt") }
        },
        dismissButton = { TextButton(onClick = onDone) { Text("Cancel") } },
    )
}

@Composable
private fun Stat(label: String, value: UInt) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Text(label, Modifier.width(96.dp))
        LinearProgressIndicator(progress = { value.toFloat() / 100_000f }, modifier = Modifier.weight(1f))
    }
}

/** A placeholder pet until the species models exist: a blob that grows and droops. */
@Composable
private fun PetFigure(species: String, status: Status, modifier: Modifier) {
    val color = when (species) {
        "sprout" -> Color(0xFF6FBF5A)
        "ember" -> Color(0xFFE0703A)
        "ripple" -> Color(0xFF4A90D9)
        else -> Color(0xFF9E9E9E)
    }
    val scale = when (status.stage) {
        Stage.EGG -> 0.45f
        Stage.BABY -> 0.55f
        Stage.CHILD -> 0.7f
        Stage.TEEN -> 0.85f
        Stage.ADULT -> 1f
    }
    Canvas(modifier) {
        val s = size.minDimension * 0.8f * scale
        val tall = if (status.stage == Stage.EGG) 1.25f else if (status.mood == Mood.DORMANT) 0.7f else 1f
        val body = Size(s, s * tall)
        val topLeft = Offset((size.width - body.width) / 2, size.height - body.height)
        drawRoundRect(color, topLeft, body, CornerRadius(body.width / 2.2f))
        if (status.stage != Stage.EGG) {
            val eye = s * 0.06f
            val y = topLeft.y + body.height * 0.35f
            val closed = status.mood == Mood.DORMANT
            listOf(0.35f, 0.65f).forEach { fx ->
                val c = Offset(topLeft.x + body.width * fx, y)
                if (closed) drawLine(Color.Black, c - Offset(eye, 0f), c + Offset(eye, 0f), strokeWidth = eye / 2)
                else drawCircle(Color.Black, eye, c)
            }
        }
    }
}

private fun Action.words() = when (this) {
    Action.FEED -> "Feed"
    Action.PLAY -> "Play"
    Action.CLEAN -> "Clean"
    Action.REST -> "Rest"
    Action.PET -> "Pet"
}

private fun Stage.words() = name.lowercase()

private fun Mood.words() = name.lowercase()
