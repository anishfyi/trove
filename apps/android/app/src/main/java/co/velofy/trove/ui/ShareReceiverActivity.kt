package co.velofy.trove.ui

import android.content.Intent
import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.CheckCircle
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import co.velofy.trove.data.IngestRequest
import co.velofy.trove.data.MemoryClass
import co.velofy.trove.data.TroveRepository
import co.velofy.trove.ui.theme.TroveTheme
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * Translucent Compose bottom-sheet Activity receiving `Intent.ACTION_SEND` (`text/plain`)
 * from Chrome, X, Reader apps, or any Android share sheet and saving straight into Trove's
 * offline SQLite store + triggering asynchronous background sync.
 */
class ShareReceiverActivity : ComponentActivity() {

    private val urlRegex = Regex("https?://\\S+", RegexOption.IGNORE_CASE)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        val repository = TroveRepository.getInstance(applicationContext)
        val sharedText = extractSharedText(intent)
        val sharedSubject = intent?.getStringExtra(Intent.EXTRA_SUBJECT)?.trim().orEmpty()
        val detectedUrl = urlRegex.find(sharedText)?.value
        val darkTheme = repository.isDarkThemePreferred()
        val savedNamespace = repository.getSavedNamespace()

        setContent {
            TroveTheme(darkTheme = darkTheme) {
                ShareCaptureBottomSheet(
                    initialTitle = sharedSubject,
                    initialContent = sharedText,
                    detectedUrl = detectedUrl,
                    initialNamespace = savedNamespace,
                    repository = repository,
                    onFinished = { savedMessage ->
                        if (savedMessage != null) {
                            Toast.makeText(applicationContext, savedMessage, Toast.LENGTH_SHORT).show()
                        }
                        finish()
                    }
                )
            }
        }
    }

    private fun extractSharedText(intent: Intent?): String {
        if (intent == null) return ""
        return when (intent.action) {
            Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
            else -> ""
        }
    }
}

@Composable
private fun ShareCaptureBottomSheet(
    initialTitle: String,
    initialContent: String,
    detectedUrl: String?,
    initialNamespace: String,
    repository: TroveRepository,
    onFinished: (String?) -> Unit
) {
    val palette = TroveTheme.palette
    val scope = rememberCoroutineScope()

    var title by remember { mutableStateOf(initialTitle) }
    var content by remember { mutableStateOf(initialContent) }
    var namespace by remember { mutableStateOf(initialNamespace) }
    var availableNamespaces by remember { mutableStateOf(listOf(initialNamespace)) }
    var tags by remember { mutableStateOf(if (detectedUrl != null) "web, clip" else "clip") }
    var selectedClass by remember {
        mutableStateOf(if (detectedUrl != null) MemoryClass.DOCUMENT else MemoryClass.FACT)
    }
    var isDocument by remember { mutableStateOf(detectedUrl != null) }
    var isSaving by remember { mutableStateOf(false) }
    var savedSuccess by remember { mutableStateOf(false) }

    LaunchedEffect(Unit) {
        availableNamespaces = repository.listNamespaces()
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.Black.copy(alpha = 0.35f))
            .clickable(
                indication = null,
                interactionSource = remember { MutableInteractionSource() }
            ) {
                if (!isSaving) onFinished(null)
            },
        contentAlignment = Alignment.BottomCenter
    ) {
        Surface(
            color = palette.bg,
            shape = RoundedCornerShape(topStart = 22.dp, topEnd = 22.dp),
            border = BorderStroke(1.dp, palette.hairline),
            shadowElevation = 12.dp,
            modifier = Modifier
                .fillMaxWidth()
                .imePadding()
                .navigationBarsPadding()
                .clickable(
                    indication = null,
                    interactionSource = remember { MutableInteractionSource() }
                ) { /* consume click inside sheet */ }
        ) {
            if (savedSuccess) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 24.dp, vertical = 32.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(10.dp)
                ) {
                    Icon(
                        imageVector = Icons.Outlined.CheckCircle,
                        contentDescription = null,
                        tint = palette.ok,
                        modifier = Modifier.size(44.dp)
                    )
                    Text(
                        text = "Saved to Trove",
                        style = MaterialTheme.typography.headlineMedium,
                        color = palette.ink
                    )
                    Text(
                        text = "Stored offline in $namespace · background sync queued",
                        style = MaterialTheme.typography.labelMedium,
                        color = palette.inkMuted
                    )
                }
            } else {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp, vertical = 18.dp),
                    verticalArrangement = Arrangement.spacedBy(12.dp)
                ) {
                    // Header
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        Column {
                            Text(
                                text = "Save to Trove",
                                style = MaterialTheme.typography.headlineMedium,
                                color = palette.ink
                            )
                            Text(
                                text = "SHARE SHEET CAPTURE · OFFLINE SQLITE",
                                style = MaterialTheme.typography.labelSmall,
                                color = palette.inkMuted
                            )
                        }
                        IconButton(onClick = { onFinished(null) }) {
                            Icon(Icons.Outlined.Close, contentDescription = "Close", tint = palette.inkMuted)
                        }
                    }

                    // Detected URL pill
                    if (!detectedUrl.isNullOrBlank()) {
                        Surface(
                            color = palette.cobaltTint,
                            shape = RoundedCornerShape(10.dp),
                            border = BorderStroke(1.dp, palette.cobalt.copy(alpha = 0.25f))
                        ) {
                            Row(
                                modifier = Modifier
                                    .fillMaxWidth()
                                    .padding(horizontal = 10.dp, vertical = 7.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp)
                            ) {
                                Icon(
                                    imageVector = Icons.Outlined.Link,
                                    contentDescription = null,
                                    tint = palette.cobalt,
                                    modifier = Modifier.size(16.dp)
                                )
                                Text(
                                    text = detectedUrl,
                                    style = MaterialTheme.typography.labelSmall,
                                    color = palette.cobalt,
                                    maxLines = 1
                                )
                            }
                        }
                    }

                    // Namespace selector row
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        availableNamespaces.forEach { ns ->
                            FilterChip(
                                selected = namespace == ns,
                                onClick = { namespace = ns },
                                label = { Text(ns, style = MaterialTheme.typography.labelSmall) }
                            )
                        }
                    }

                    OutlinedTextField(
                        value = title,
                        onValueChange = { title = it },
                        label = { Text("Headline (optional)") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth()
                    )

                    OutlinedTextField(
                        value = content,
                        onValueChange = { content = it },
                        label = { Text("Shared quote, link, or note") },
                        minLines = 3,
                        maxLines = 6,
                        modifier = Modifier.fillMaxWidth()
                    )

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(6.dp)
                    ) {
                        listOf(
                            MemoryClass.DOCUMENT,
                            MemoryClass.FACT,
                            MemoryClass.CONCEPT,
                            MemoryClass.PREFERENCE,
                            MemoryClass.DECISION
                        ).forEach { cls ->
                            FilterChip(
                                selected = selectedClass == cls,
                                onClick = {
                                    selectedClass = cls
                                    isDocument = cls == MemoryClass.DOCUMENT
                                },
                                label = { Text(cls.label, style = MaterialTheme.typography.labelSmall) }
                            )
                        }
                    }

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalAlignment = Alignment.CenterVertically
                    ) {
                        OutlinedTextField(
                            value = tags,
                            onValueChange = { tags = it },
                            label = { Text("Tags") },
                            singleLine = true,
                            modifier = Modifier.weight(1f)
                        )
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            Text("Doc ■", style = MaterialTheme.typography.labelSmall, color = palette.inkMuted)
                            Switch(
                                checked = isDocument,
                                onCheckedChange = {
                                    isDocument = it
                                    if (it) selectedClass = MemoryClass.DOCUMENT
                                }
                            )
                        }
                    }

                    Spacer(Modifier.height(2.dp))

                    Button(
                        onClick = {
                            if (content.isBlank() || isSaving) return@Button
                            isSaving = true
                            scope.launch {
                                val parsedTags = tags.split(',', ' ')
                                    .map { it.trim().removePrefix("#") }
                                    .filter { it.isNotEmpty() }
                                    .distinct()

                                repository.remember(
                                    namespace = namespace,
                                    request = IngestRequest(
                                        content = content.trim(),
                                        title = title.trim().takeIf { it.isNotEmpty() },
                                        memoryClass = if (isDocument) MemoryClass.DOCUMENT else selectedClass,
                                        isDocument = isDocument,
                                        sourceUrl = detectedUrl,
                                        tags = parsedTags
                                    )
                                )
                                // Fire-and-forget sync attempt (fails silently if offline)
                                launch {
                                    runCatching { repository.syncNamespace(namespace) }
                                }
                                savedSuccess = true
                                delay(650L)
                                onFinished("Saved to Trove ($namespace)")
                            }
                        },
                        enabled = content.isNotBlank() && !isSaving,
                        colors = ButtonDefaults.buttonColors(containerColor = palette.cobalt),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Text(if (isSaving) "Saving..." else "Save to Trove Memory")
                    }
                }
            }
        }
    }
}
