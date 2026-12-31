package com.darkshadow.resonance.features

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.darkshadow.resonance.core.CoreClient
import com.darkshadow.resonance.core.HostClass
import com.darkshadow.resonance.core.HttpLoginPolicy
import com.darkshadow.resonance.core.classifyHost
import com.darkshadow.resonance.core.hostnameOf
import com.darkshadow.resonance.core.httpLoginPolicy
import com.darkshadow.resonance.core.redactAuthInText
import com.darkshadow.resonance.core.safeCoreErrorMessage
import com.darkshadow.resonance.core.sanitizeErrorMessage
import com.darkshadow.resonance.platform.LoginLockoutStore
import com.darkshadow.resonance.platform.OnboardingPath
import com.darkshadow.resonance.platform.OnboardingStatus
import com.darkshadow.resonance.platform.OnboardingStep
import com.darkshadow.resonance.platform.OnboardingStore
import com.darkshadow.resonance.platform.ServerCredentialStore
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import uniffi.resonance.FfiException
import uniffi.resonance.ServerCredentials
import uniffi.resonance.SnapshotSyncPhase
import uniffi.resonance.StreamQuality
import java.security.SecureRandom
import java.util.Locale

private enum class ConnectionStatus { IDLE, TESTING, SUCCESS, FAILED, BLOCKED }

private enum class HttpGate { NONE, CONFIRM_PRIVATE, TYPED_PUBLIC }

private class OnboardingLockoutException(val remainingMs: Long) : Exception("login locked out")

private class NoStoredCredentialsException : Exception("No stored server credentials")

@Composable
fun OnboardingFeatureScreen(
    core: CoreClient,
    credentialStore: ServerCredentialStore,
    onboardingStore: OnboardingStore,
    isOnline: Boolean = true,
) {
    val savedState by onboardingStore.state.collectAsState()
    val library by core.library.collectAsState()
    val context = LocalContext.current
    val lockoutStore = remember(context) { LoginLockoutStore(context) }
    val scope = rememberCoroutineScope()

    val initialStep = if (
        savedState.step == OnboardingStep.SYNC && savedState.path == null
    ) {
        OnboardingStep.WELCOME
    } else {
        savedState.step
    }
    val initialPath = if (
        initialStep == OnboardingStep.CONNECT && savedState.path == null
    ) {
        OnboardingPath.SERVER
    } else {
        savedState.path
    }

    var step by remember { mutableStateOf(initialStep) }
    var path by remember { mutableStateOf(initialPath) }
    var serverUrl by remember { mutableStateOf("") }
    var username by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var selectedSavedId by remember { mutableStateOf<String?>(null) }
    var savedServers by remember { mutableStateOf<List<ServerCredentials>>(emptyList()) }
    var vaultWarning by remember { mutableStateOf<String?>(null) }
    var connectionStatus by remember { mutableStateOf(ConnectionStatus.IDLE) }
    var connectionMessage by remember { mutableStateOf("") }
    var connectionLabel by remember { mutableStateOf("") }
    var httpGate by remember { mutableStateOf(HttpGate.NONE) }
    var httpConfirmText by remember { mutableStateOf("") }
    var httpConfirmError by remember { mutableStateOf("") }
    var connectedCredentials by remember { mutableStateOf<ServerCredentials?>(null) }
    var syncLaunchError by remember { mutableStateOf<String?>(null) }
    var syncStarting by remember { mutableStateOf(false) }
    var autoStartHandled by remember { mutableStateOf(false) }
    var demoReady by remember { mutableStateOf(false) }
    var prefError by remember { mutableStateOf<String?>(null) }
    var capInput by remember {
        mutableStateOf(formatCapGb(library?.downloadStorageCapBytes ?: DEFAULT_CAP_BYTES))
    }
    var capDirty by remember { mutableStateOf(false) }
    var capMessage by remember { mutableStateOf<String?>(null) }
    var capError by remember { mutableStateOf<String?>(null) }

    val requireHttps = library?.requireHttps ?: true
    val capBytes = library?.downloadStorageCapBytes ?: DEFAULT_CAP_BYTES
    LaunchedEffect(capBytes) {
        if (!capDirty) capInput = formatCapGb(capBytes)
    }

    fun persist(
        nextStep: OnboardingStep,
        nextPath: OnboardingPath?,
    ) {
        onboardingStore.update {
            it.copy(
                status = OnboardingStatus.PENDING,
                step = nextStep,
                path = nextPath,
            )
        }
    }

    fun resetConnection() {
        connectionStatus = ConnectionStatus.IDLE
        connectionMessage = ""
        connectionLabel = ""
        httpGate = HttpGate.NONE
        httpConfirmText = ""
        httpConfirmError = ""
    }

    fun runPreference(block: () -> Unit) {
        prefError = null
        scope.launch {
            val outcome = runCatching { withContext(Dispatchers.IO) { block() } }
            outcome.onFailure { error ->
                prefError = safeCoreErrorMessage(error, "Unable to update preference.")
            }
        }
    }

    fun toggleRequireHttps(value: Boolean) {
        runPreference { core.setRequireHttps(value) }
        httpGate = HttpGate.NONE
        httpConfirmText = ""
        httpConfirmError = ""
        if (connectionStatus != ConnectionStatus.IDLE && connectionStatus != ConnectionStatus.TESTING) {
            resetConnection()
        }
    }

    fun validateUrl(url: String): String? {
        val trimmed = url.trim()
        if (trimmed.isEmpty()) return "Server URL is required."
        val uri = runCatching { java.net.URI(trimmed) }.getOrNull()
            ?: return "Invalid URL format. Example: https://music.yourdomain.com"
        val scheme = uri.scheme?.lowercase(Locale.US)
        if (scheme != "https" && scheme != "http") {
            return "Server URL must start with https:// or http://"
        }
        if (uri.host.isNullOrBlank()) {
            return "Server URL must have a valid hostname."
        }
        if (!uri.userInfo.isNullOrEmpty()) {
            return "Server URL must not include credentials."
        }
        return null
    }

    fun startSync(credentials: ServerCredentials? = null) {
        if (syncStarting || path == OnboardingPath.DEMO) return
        syncLaunchError = null
        if (!isOnline) {
            syncLaunchError = "You are offline. Reconnect and retry the sync."
            return
        }
        syncStarting = true
        val explicit = credentials ?: connectedCredentials
        scope.launch {
            val outcome = runCatching {
                withContext(Dispatchers.IO) {
                    val stored = explicit ?: runCatching { credentialStore.load() }.getOrNull()
                        ?: throw NoStoredCredentialsException()
                    core.startLibrarySync(stored)
                }
            }
            syncStarting = false
            outcome.onFailure { error ->
                if (error is NoStoredCredentialsException) {
                    connectionMessage = "Connect a server before syncing."
                    connectionStatus = ConnectionStatus.IDLE
                    path = OnboardingPath.SERVER
                    persist(OnboardingStep.CONNECT, OnboardingPath.SERVER)
                    step = OnboardingStep.CONNECT
                } else {
                    syncLaunchError = sanitizeErrorMessage(
                        error,
                        "Sync could not start. Check the connection and try again.",
                    )
                }
            }
        }
    }

    LaunchedEffect(step) {
        if (step == OnboardingStep.CONNECT) {
            val outcome = runCatching { credentialStore.list() }
            outcome.onSuccess { loaded ->
                savedServers = loaded
                if (serverUrl.isBlank() && username.isBlank()) {
                    loaded.firstOrNull()?.let { first ->
                        serverUrl = first.serverUrl
                        username = first.username
                        selectedSavedId = first.serverId
                    }
                }
                if (selectedSavedId == null) {
                    selectedSavedId = loaded.firstOrNull {
                        it.serverUrl.trim().trimEnd('/') == serverUrl.trim().trimEnd('/') &&
                            it.username == username.trim()
                    }?.serverId
                }
            }.onFailure {
                    vaultWarning = "Saved servers could not be loaded from secure storage."
                }
        }
    }

    LaunchedEffect(step) {
        if (step == OnboardingStep.SYNC && path != OnboardingPath.DEMO && !autoStartHandled) {
            autoStartHandled = true
            val snapshot = core.library.value
            if (snapshot?.syncing != true &&
                snapshot?.syncPhase != SnapshotSyncPhase.COMPLETE
            ) {
                startSync(connectedCredentials)
            }
        }
    }

    LaunchedEffect(step, path) {
        if (step == OnboardingStep.SYNC && path == OnboardingPath.DEMO) {
            demoReady = false
            delay(350)
            demoReady = true
        } else {
            demoReady = false
        }
    }

    fun runConnectionTest(allowInsecure: Boolean) {
        connectionStatus = ConnectionStatus.TESTING
        val host = hostnameOf(serverUrl)
        connectionMessage = if (allowInsecure) {
            "Connecting over unencrypted HTTP to $host…"
        } else {
            "Testing connection to $host…"
        }
        val saved = savedServers.firstOrNull { it.serverId == selectedSavedId }
        val useSaved = saved != null && password.isEmpty()
        val url = serverUrl.trim()
        val user = username.trim()
        val secret = password
        scope.launch {
            val outcome = runCatching {
                withContext(Dispatchers.IO) {
                    val remaining = lockoutStore.remainingLockoutMs(url)
                    if (remaining > 0L) throw OnboardingLockoutException(remaining)
                    try {
                        val credentials = if (useSaved) {
                            core.connectSavedServer(saved!!, allowInsecure)
                        } else {
                            core.connectServerWithInsecure(
                                url,
                                user,
                                secret,
                                randomSalt(),
                                allowInsecure,
                            )
                        }
                        lockoutStore.clear(url)
                        core.reportCredentialError(null)
                        credentials
                    } catch (error: Throwable) {
                        lockoutStore.recordFailure(url)
                        throw error
                    }
                }
            }
            outcome.onSuccess { credentials ->
                connectedCredentials = credentials
                vaultWarning = runCatching { credentialStore.save(credentials) }.exceptionOrNull()?.let {
                    "Secure storage unavailable — credentials are only kept in memory for this session."
                }
                password = ""
                connectionLabel = host
                connectionStatus = ConnectionStatus.SUCCESS
                connectionMessage = if (allowInsecure) {
                    "Connected to $host over HTTP (unencrypted)."
                } else {
                    "Connected to $host."
                }
                path = OnboardingPath.SERVER
                persist(OnboardingStep.CONNECT, OnboardingPath.SERVER)
                selectedSavedId = credentials.serverId
                runCatching { credentialStore.list() }.onSuccess { savedServers = it }
            }.onFailure { error ->
                connectionStatus = ConnectionStatus.FAILED
                connectionMessage = when {
                    error is OnboardingLockoutException ->
                        "Too many failed attempts. Try again in ${
                            (error.remainingMs + 999L) / 1000L
                        }s."
                    error is FfiException.Failure && error.code == "Auth" ->
                        "Wrong username or password. Check your credentials and try again."
                    else -> sanitizeErrorMessage(error, "Could not connect to the server.")
                }
                httpGate = HttpGate.NONE
                httpConfirmText = ""
                httpConfirmError = ""
            }
        }
    }

    fun proceedConnectionTest(allowInsecure: Boolean) {
        if (connectionStatus == ConnectionStatus.TESTING) return
        if (serverUrl.trim().isEmpty() || username.trim().isEmpty()) {
            connectionStatus = ConnectionStatus.FAILED
            connectionMessage = "Enter the server URL and username."
            return
        }
        if (selectedSavedId == null && password.isEmpty()) {
            connectionStatus = ConnectionStatus.FAILED
            connectionMessage = "Enter your password."
            return
        }
        runConnectionTest(allowInsecure)
    }

    fun testConnection() {
        if (connectionStatus == ConnectionStatus.TESTING) return
        connectionMessage = ""
        connectionLabel = ""
        httpGate = HttpGate.NONE
        httpConfirmText = ""
        httpConfirmError = ""
        serverUrl = serverUrl.trim()
        username = username.trim()
        if (serverUrl.isEmpty()) {
            connectionStatus = ConnectionStatus.FAILED
            connectionMessage = "Enter the server URL."
            return
        }
        val urlError = validateUrl(serverUrl)
        if (urlError != null) {
            connectionStatus = ConnectionStatus.FAILED
            connectionMessage = urlError
            return
        }
        when (httpLoginPolicy(serverUrl, requireHttps)) {
            HttpLoginPolicy.BLOCK -> {
                connectionStatus = ConnectionStatus.BLOCKED
                connectionMessage =
                    "HTTPS is required: this is a public host reached over plain HTTP, so your " +
                        "credentials would travel unencrypted. Use https://, or turn off “Require HTTPS”."
            }
            HttpLoginPolicy.ALLOW -> proceedConnectionTest(allowInsecure = false)
            HttpLoginPolicy.ACKNOWLEDGE -> {
                connectionStatus = ConnectionStatus.IDLE
                connectionMessage = ""
                httpGate = HttpGate.NONE
                if (classifyHost(serverUrl) == HostClass.PUBLIC) {
                    httpGate = HttpGate.TYPED_PUBLIC
                } else {
                    val serverId = selectedSavedId
                        ?: "${serverUrl.trim().removeSuffix("/")}::${username.trim()}"
                            .lowercase(Locale.US)
                    scope.launch {
                        val acked = runCatching {
                            withContext(Dispatchers.IO) { core.serverAllowInsecure(serverId) }
                        }.getOrDefault(false)
                        if (acked) {
                            proceedConnectionTest(allowInsecure = true)
                        } else {
                            httpGate = HttpGate.CONFIRM_PRIVATE
                        }
                    }
                }
            }
        }
    }

    fun continueToSync() {
        if (connectionStatus != ConnectionStatus.SUCCESS) return
        path = OnboardingPath.SERVER
        persist(OnboardingStep.SYNC, OnboardingPath.SERVER)
        step = OnboardingStep.SYNC
        startSync(connectedCredentials)
    }

    fun chooseDemo() {
        resetConnection()
        path = OnboardingPath.DEMO
        persist(OnboardingStep.SYNC, OnboardingPath.DEMO)
        step = OnboardingStep.SYNC
    }

    fun saveCap(andThen: (() -> Unit)? = null) {
        val gb = capInput.trim().toDoubleOrNull()
        if (gb == null || !gb.isFinite() || gb < 1.0 || gb > MAX_CAP_GB) {
            capError = "Enter a cache cap between 1 and 100 GB."
            return
        }
        capError = null
        capMessage = null
        scope.launch {
            val outcome = runCatching {
                withContext(Dispatchers.IO) {
                    core.setDownloadStorageCapBytes((gb * BYTES_PER_GB).toULong())
                }
            }
            outcome.onSuccess {
                capDirty = false
                capInput = formatGbNumber(gb)
                capMessage = "Cache cap set to ${formatGbNumber(gb)} GB."
                andThen?.invoke()
            }.onFailure { error ->
                capError = safeCoreErrorMessage(error, "Unable to update cache cap.")
            }
        }
    }

    val isDemoPath = path == OnboardingPath.DEMO
    val syncing = !isDemoPath && library?.syncing == true
    val syncPhase = library?.syncPhase ?: SnapshotSyncPhase.IDLE
    val syncSuccess = if (isDemoPath) {
        demoReady
    } else {
        !syncing && syncPhase == SnapshotSyncPhase.COMPLETE
    }
    val coreSyncFailed = !isDemoPath && !syncing && syncPhase == SnapshotSyncPhase.FAILED
    val syncFailed = !isDemoPath && (coreSyncFailed || syncLaunchError != null)
    val syncErrorText = syncLaunchError
        ?: library?.syncError?.let { redactAuthInText(it) }
        ?: "Sync failed."
    val demoTotal = 18UL
    val syncCompleted = if (isDemoPath) {
        if (demoReady) demoTotal else 8UL
    } else {
        library?.syncCompleted ?: 0UL
    }
    val syncTotal = if (isDemoPath) demoTotal else library?.syncTotal ?: 0UL
    val syncPercent = if (syncSuccess) {
        100
    } else if (syncTotal > 0UL) {
        ((syncCompleted * 100UL) / syncTotal).toInt().coerceIn(0, 100)
    } else {
        0
    }
    val syncLabel = when {
        syncSuccess -> "Sync complete — library is ready"
        syncFailed -> "Sync paused"
        isDemoPath -> "Preparing demo library"
        else -> when (syncPhase) {
            SnapshotSyncPhase.CONNECTING -> "Connecting"
            SnapshotSyncPhase.ARTISTS -> "Indexing artists"
            SnapshotSyncPhase.ALBUMS -> "Indexing albums"
            SnapshotSyncPhase.TRACKS -> "Indexing tracks"
            SnapshotSyncPhase.COMPLETE -> "Sync complete"
            else -> "Preparing library sync"
        }
    }

    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
        Column(
            modifier = Modifier
                .widthIn(max = 720.dp)
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(20.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text("Resonance", style = MaterialTheme.typography.titleLarge)
            Text(
                "  Premium",
                style = MaterialTheme.typography.labelMedium,
                color = MaterialTheme.colorScheme.primary,
            )
            Column(modifier = Modifier.weight(1f)) {}
            TextButton(onClick = { onboardingStore.skip() }) {
                Text("Skip for now")
            }
        }

        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            listOf(
                OnboardingStep.WELCOME to "Welcome",
                OnboardingStep.CONNECT to "Connect",
                OnboardingStep.SYNC to "Sync & defaults",
            ).forEachIndexed { index, (id, label) ->
                val active = step == id
                val done = step.ordinal > id.ordinal
                Text(
                    text = "${if (done) "✓" else "${index + 1}"} $label",
                    style = MaterialTheme.typography.labelMedium,
                    color = if (active) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                    modifier = Modifier.semantics {
                        contentDescription = when {
                            active -> "Step ${index + 1} of 3: $label, current"
                            done -> "Step ${index + 1} of 3: $label, completed"
                            else -> "Step ${index + 1} of 3: $label"
                        }
                    },
                )
            }
        }
        LinearProgressIndicator(
            progress = { (step.ordinal + 1) / 3f },
            modifier = Modifier.fillMaxWidth(),
        )

        when (step) {
            OnboardingStep.WELCOME -> {
                Text(
                    "Welcome to Resonance Premium",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.primary,
                )
                Text(
                    "Your music, settled in before the first track.",
                    style = MaterialTheme.typography.headlineMedium,
                    modifier = Modifier.semantics { heading() },
                )
                Text(
                    "Connect a Navidrome, Gonic or Subsonic server — or try the built-in demo " +
                        "library first. A few quiet defaults, then your music is ready.",
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                listOf(
                    "Original files" to
                        "No transcode by default — the exact FLAC/ALAC your server stores.",
                    "Offline-first" to
                        "Albums, tracks and artwork stay in your Synced catalog for instant browsing, even offline.",
                    "Zero telemetry" to
                        "No analytics, no pings. Scrobbling stays off unless you opt in.",
                ).forEach { (title, body) ->
                    Column {
                        Text(title, style = MaterialTheme.typography.titleSmall)
                        Text(
                            body,
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
                Card(modifier = Modifier.fillMaxWidth()) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text("Try the demo library", style = MaterialTheme.typography.titleMedium)
                        Text(
                            "Sample albums, a mock sync and local demo tracks you can play " +
                                "offline. No server or account needed.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Button(
                            onClick = { chooseDemo() },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text("Open demo library")
                        }
                    }
                }
                Card(modifier = Modifier.fillMaxWidth()) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text("Connect your server", style = MaterialTheme.typography.titleMedium)
                        Text(
                            "Point Resonance at your own music. HTTPS required by default; saved " +
                                "servers are right there when you come back.",
                            style = MaterialTheme.typography.bodySmall,
                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                        Button(
                            onClick = {
                                path = OnboardingPath.SERVER
                                persist(OnboardingStep.CONNECT, OnboardingPath.SERVER)
                                step = OnboardingStep.CONNECT
                            },
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text("Connect server")
                        }
                    }
                }
            }

            OnboardingStep.CONNECT -> {
                Text(
                    "Step 02 · Connect",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.primary,
                )
                Text(
                    "Where does your music live?",
                    style = MaterialTheme.typography.headlineMedium,
                    modifier = Modifier.semantics { heading() },
                )
                Text(
                    "Pick a saved server or type a new address. We test the connection before moving on.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                vaultWarning?.let { warning ->
                    Text(
                        warning,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                Card(modifier = Modifier.fillMaxWidth()) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text("Saved servers", style = MaterialTheme.typography.titleSmall)
                        if (savedServers.isEmpty()) {
                            Text(
                                "No saved servers yet. Enter a server address to get started.",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        } else {
                            savedServers.forEach { server ->
                                val selected = selectedSavedId == server.serverId
                                val hostLabel = server.serverUrl
                                val secureLabel = if (hostLabel.startsWith("http://")) "HTTP" else "HTTPS"
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .heightIn(min = 48.dp)
                                        .selectable(
                                            selected = selected,
                                            role = Role.RadioButton,
                                            onClick = {
                                                selectedSavedId = server.serverId
                                                serverUrl = server.serverUrl
                                                username = server.username
                                                password = ""
                                                resetConnection()
                                                path = OnboardingPath.SERVER
                                                persist(
                                                    OnboardingStep.CONNECT,
                                                    OnboardingPath.SERVER,
                                                )
                                            },
                                        )
                                        .semantics {
                                            contentDescription =
                                                "Saved server ${server.username} at $hostLabel"
                                        }
                                        .padding(vertical = 6.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    RadioButton(selected = selected, onClick = null)
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            server.username,
                                            style = MaterialTheme.typography.bodyMedium,
                                        )
                                        Text(
                                            hostLabel,
                                            style = MaterialTheme.typography.labelSmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                    }
                                    Text(
                                        secureLabel,
                                        style = MaterialTheme.typography.labelSmall,
                                        color = if (secureLabel == "HTTP") {
                                            MaterialTheme.colorScheme.error
                                        } else {
                                            MaterialTheme.colorScheme.primary
                                        },
                                    )
                                }
                            }
                        }
                        HorizontalDivider()
                        OutlinedTextField(
                            value = serverUrl,
                            onValueChange = {
                                serverUrl = it
                                selectedSavedId = null
                                resetConnection()
                            },
                            label = { Text("Server URL") },
                            placeholder = { Text("https://music.yourdomain.com") },
                            singleLine = true,
                            modifier = Modifier
                                .fillMaxWidth()
                                .semantics { contentDescription = "Server URL" },
                        )
                        OutlinedTextField(
                            value = username,
                            onValueChange = {
                                username = it
                                selectedSavedId = null
                                resetConnection()
                            },
                            label = { Text("Username") },
                            singleLine = true,
                            modifier = Modifier
                                .fillMaxWidth()
                                .semantics { contentDescription = "Username" },
                        )
                        OutlinedTextField(
                            value = password,
                            onValueChange = {
                                password = it
                                selectedSavedId = null
                                resetConnection()
                            },
                            label = { Text("Password") },
                            singleLine = true,
                            visualTransformation = PasswordVisualTransformation(),
                            modifier = Modifier
                                .fillMaxWidth()
                                .semantics { contentDescription = "Password" },
                        )
                        TogglePreferenceRow(
                            title = "Require HTTPS",
                            description = "Public HTTP is blocked. Private LAN HTTP asks for one " +
                                "confirmation; with this off, public hosts require typing the hostname.",
                            checked = requireHttps,
                            onCheckedChange = { toggleRequireHttps(it) },
                        )
                        when (httpGate) {
                            HttpGate.CONFIRM_PRIVATE -> {
                                Text(
                                    "Insecure Connection Warning",
                                    style = MaterialTheme.typography.titleSmall,
                                    color = MaterialTheme.colorScheme.error,
                                )
                                Text(
                                    "You are about to connect over unencrypted HTTP to a " +
                                        "local/private host. Your password never leaves this " +
                                        "device unhashed, but the sign-in key sent in its place " +
                                        "travels in plain text on this network.",
                                    style = MaterialTheme.typography.bodySmall,
                                )
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Button(
                                        onClick = {
                                            httpGate = HttpGate.NONE
                                            proceedConnectionTest(allowInsecure = true)
                                        },
                                        enabled = connectionStatus != ConnectionStatus.TESTING,
                                        modifier = Modifier.weight(1f),
                                    ) {
                                        Text("Connect anyway")
                                    }
                                    TextButton(
                                        onClick = {
                                            httpGate = HttpGate.NONE
                                            httpConfirmText = ""
                                            httpConfirmError = ""
                                        },
                                        modifier = Modifier.weight(1f),
                                    ) {
                                        Text("Go back")
                                    }
                                }
                            }
                            HttpGate.TYPED_PUBLIC -> {
                                Text(
                                    "Public HTTP Server",
                                    style = MaterialTheme.typography.titleSmall,
                                    color = MaterialTheme.colorScheme.error,
                                )
                                Text(
                                    "This host is not private. Connecting over HTTP sends a " +
                                        "sign-in key derived from your password in plain text " +
                                        "over the public internet. Type the hostname below to " +
                                        "confirm you understand the risk.",
                                    style = MaterialTheme.typography.bodySmall,
                                )
                                val expectedHost = hostnameOf(serverUrl)
                                OutlinedTextField(
                                    value = httpConfirmText,
                                    onValueChange = {
                                        httpConfirmText = it
                                        httpConfirmError = ""
                                    },
                                    label = { Text("Hostname") },
                                    placeholder = { Text(expectedHost) },
                                    singleLine = true,
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .semantics { contentDescription = "Hostname" },
                                )
                                if (httpConfirmError.isNotEmpty()) {
                                    Text(
                                        httpConfirmError,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.error,
                                    )
                                }
                                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                                    Button(
                                        onClick = {
                                            if (httpConfirmText.trim().lowercase(Locale.US) !=
                                                expectedHost.lowercase(Locale.US)
                                            ) {
                                                httpConfirmError =
                                                    "Type “$expectedHost” exactly to continue over HTTP."
                                            } else {
                                                httpConfirmError = ""
                                                httpConfirmText = ""
                                                httpGate = HttpGate.NONE
                                                proceedConnectionTest(allowInsecure = true)
                                            }
                                        },
                                        enabled = connectionStatus != ConnectionStatus.TESTING,
                                        modifier = Modifier.weight(1f),
                                    ) {
                                        Text("Connect Over HTTP")
                                    }
                                    TextButton(
                                        onClick = {
                                            httpGate = HttpGate.NONE
                                            httpConfirmText = ""
                                            httpConfirmError = ""
                                        },
                                        modifier = Modifier.weight(1f),
                                    ) {
                                        Text("Go back")
                                    }
                                }
                            }
                            HttpGate.NONE -> Unit
                        }
                        when (connectionStatus) {
                            ConnectionStatus.TESTING -> {
                                Row(
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                                ) {
                                    CircularProgressIndicator(
                                        modifier = Modifier.size(18.dp),
                                        strokeWidth = 2.dp,
                                    )
                                    Text(
                                        connectionMessage,
                                        style = MaterialTheme.typography.bodySmall,
                                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                                    )
                                }
                            }
                            ConnectionStatus.SUCCESS -> {
                                Text(
                                    connectionMessage,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.primary,
                                )
                            }
                            ConnectionStatus.FAILED,
                            ConnectionStatus.BLOCKED,
                            -> {
                                Text(
                                    connectionMessage,
                                    style = MaterialTheme.typography.bodySmall,
                                    color = MaterialTheme.colorScheme.error,
                                )
                            }
                            ConnectionStatus.IDLE -> Unit
                        }
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Button(
                                onClick = { testConnection() },
                                enabled = connectionStatus != ConnectionStatus.TESTING &&
                                    serverUrl.trim().isNotEmpty(),
                                modifier = Modifier.weight(1f),
                            ) {
                                Text(
                                    if (connectionStatus == ConnectionStatus.TESTING) {
                                        "Testing…"
                                    } else {
                                        "Test connection"
                                    },
                                )
                            }
                            Button(
                                onClick = { continueToSync() },
                                enabled = connectionStatus == ConnectionStatus.SUCCESS,
                                modifier = Modifier.weight(1f),
                            ) {
                                Text("Continue")
                            }
                        }
                    }
                }
                TextButton(
                    onClick = {
                        resetConnection()
                        persist(OnboardingStep.WELCOME, path)
                        step = OnboardingStep.WELCOME
                    },
                ) {
                    Text("Back")
                }
            }

            OnboardingStep.SYNC -> {
                Text(
                    "Step 03 · Sync & defaults",
                    style = MaterialTheme.typography.labelLarge,
                    color = MaterialTheme.colorScheme.primary,
                )
                Text(
                    "Bringing your library in.",
                    style = MaterialTheme.typography.headlineMedium,
                    modifier = Modifier.semantics { heading() },
                )
                val host = connectionLabel.ifBlank {
                    hostnameOf(serverUrl).ifBlank { "your server" }
                }
                Text(
                    if (isDemoPath) {
                        "Indexing the demo library while you tune the defaults below."
                    } else {
                        "Indexing from $host while you tune the defaults below."
                    },
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Card(modifier = Modifier.fillMaxWidth()) {
                    Column(
                        modifier = Modifier.padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Text(
                                syncLabel,
                                style = MaterialTheme.typography.titleSmall,
                                modifier = Modifier.weight(1f),
                            )
                            Text(
                                "$syncPercent%",
                                style = MaterialTheme.typography.titleMedium,
                                color = MaterialTheme.colorScheme.primary,
                            )
                        }
                        LinearProgressIndicator(
                            progress = { syncPercent / 100f },
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Row {
                            Text(
                                "Items indexed",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.weight(1f),
                            )
                            val countText =
                                "$syncCompleted / ${if (syncTotal > 0UL) syncTotal.toString() else "—"}"
                            Text(
                                countText,
                                style = MaterialTheme.typography.labelMedium,
                                modifier = Modifier.semantics {
                                    contentDescription = "Sync count $countText"
                                },
                            )
                        }
                        if (syncFailed) {
                            Text(
                                "Sync failed: $syncErrorText",
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.error,
                            )
                            Button(
                                onClick = { startSync(connectedCredentials) },
                                enabled = !syncing && !syncStarting,
                            ) {
                                Text("Retry sync")
                            }
                        }
                    }
                }
                Text("Defaults for this device", style = MaterialTheme.typography.titleMedium)
                prefError?.let { message ->
                    Text(
                        message,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                Text("Streaming quality", style = MaterialTheme.typography.titleSmall)
                Column(modifier = Modifier.selectableGroup()) {
                    val quality = library?.streamQuality ?: StreamQuality.Original
                    qualityOptions.forEach { option ->
                        val selected = option == quality
                        val label = streamQualityLabel(option)
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .selectable(
                                    selected = selected,
                                    role = Role.RadioButton,
                                    onClick = {
                                        if (!selected) {
                                            runPreference { core.setStreamQuality(option) }
                                        }
                                    },
                                )
                                .semantics { contentDescription = label }
                                .padding(vertical = 4.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            RadioButton(selected = selected, onClick = null)
                            Text(label, style = MaterialTheme.typography.bodyMedium)
                        }
                    }
                }
                TogglePreferenceRow(
                    title = "Wi-Fi-only downloads",
                    description = "Keep offline downloads off cellular data. On by default.",
                    checked = library?.wifiOnlyDownloads ?: true,
                    onCheckedChange = { runPreference { core.setWifiOnlyDownloads(it) } },
                )
                Text("Offline cache cap", style = MaterialTheme.typography.titleSmall)
                Text(
                    "Oldest downloads are evicted past this limit. 10 GB by default.",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    OutlinedTextField(
                        value = capInput,
                        onValueChange = {
                            capInput = it
                            capDirty = true
                            capMessage = null
                            capError = null
                        },
                        label = { Text("Cache cap (GB)") },
                        singleLine = true,
                        modifier = Modifier
                            .weight(1f)
                            .semantics { contentDescription = "Cache cap (GB)" },
                    )
                    Button(onClick = { saveCap() }) {
                        Text("Save cap")
                    }
                }
                capMessage?.let { message ->
                    Text(message, style = MaterialTheme.typography.bodySmall)
                }
                capError?.let { message ->
                    Text(
                        message,
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                TogglePreferenceRow(
                    title = "Require HTTPS",
                    description = "Same security preference as the connect step.",
                    checked = requireHttps,
                    onCheckedChange = { toggleRequireHttps(it) },
                )
                TogglePreferenceRow(
                    title = "Scrobbling",
                    description = "Off by default. Turning this on is an explicit opt-in to " +
                        "submitting plays to your server's Last.fm / ListenBrainz scrobbler.",
                    checked = library?.scrobbleEnabled ?: false,
                    onCheckedChange = { runPreference { core.setScrobbleEnabled(it) } },
                )
                if (library?.scrobbleEnabled == true) {
                    Text(
                        "Opted in — plays will be scrobbled once you finish setup.",
                        style = MaterialTheme.typography.bodySmall,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    TextButton(
                        onClick = {
                            resetConnection()
                            if (isDemoPath) {
                                path = null
                                persist(OnboardingStep.WELCOME, null)
                                step = OnboardingStep.WELCOME
                            } else {
                                persist(OnboardingStep.CONNECT, path ?: OnboardingPath.SERVER)
                                step = OnboardingStep.CONNECT
                            }
                        },
                        enabled = !syncing && !syncStarting,
                    ) {
                        Text("Back")
                    }
                    Column(modifier = Modifier.weight(1f)) {}
                    Button(
                        onClick = {
                            if (capDirty) {
                                saveCap { onboardingStore.complete() }
                            } else {
                                onboardingStore.complete()
                            }
                        },
                        enabled = syncSuccess,
                    ) {
                        Text("Finish setup")
                    }
                }
            }
        }
        }
    }
}

private fun randomSalt(): String {
    val bytes = ByteArray(16)
    SecureRandom().nextBytes(bytes)
    return bytes.joinToString("") { "%02x".format(it) }
}
