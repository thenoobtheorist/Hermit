package com.thenoobtheorist.hermit

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.Orientation
import androidx.compose.foundation.gestures.draggable
import androidx.compose.foundation.gestures.rememberDraggableState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Reply
import androidx.compose.material.icons.automirrored.filled.Send
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.BugReport
import androidx.compose.material.icons.filled.ChatBubble
import androidx.compose.material.icons.filled.Close
import androidx.compose.material.icons.filled.GraphicEq
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DrawerValue
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ModalDrawerSheet
import androidx.compose.material3.ModalNavigationDrawer
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDrawerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.thenoobtheorist.hermit.ui.theme.CreatorBadgePill
import com.thenoobtheorist.hermit.ui.theme.CreatorHammerBlockCanvas
import com.thenoobtheorist.hermit.ui.theme.HermitColors
import com.thenoobtheorist.hermit.ui.theme.HermitMono
import com.thenoobtheorist.hermit.ui.theme.HermitTheme
import kotlinx.coroutines.launch
import uniffi.hermit_core.ChannelInfo
import uniffi.hermit_core.ChannelKind
import uniffi.hermit_core.ChatMessage
import uniffi.hermit_core.RetentionPolicy
import uniffi.hermit_core.UserBadge
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.roundToInt

class MainActivity : ComponentActivity() {
    private val viewModel by viewModels<HermitViewModel>()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        viewModel.handleIncomingUri(intent?.data)
        setContent {
            HermitTheme {
                HermitRootScreen(viewModel)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        viewModel.handleIncomingUri(intent.data)
    }
}

@Composable
private fun HermitRootScreen(viewModel: HermitViewModel) {
    val shakeOffset = if (viewModel.menacingActive) {
        val infinite = rememberInfiniteTransition(label = "menacing_shake")
        val valPx by infinite.animateFloat(
            initialValue = -8f,
            targetValue = 8f,
            animationSpec = infiniteRepeatable(tween(70, easing = LinearEasing), RepeatMode.Reverse),
            label = "shake_x"
        )
        valPx
    } else 0f

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(HermitColors.Background)
            .offset { IntOffset(shakeOffset.roundToInt(), 0) }
    ) {
        if (viewModel.client == null) {
            OnboardingScreen(viewModel)
        } else {
            WorkspaceScreen(viewModel)
        }

        StandOverlays(viewModel)
    }
}

@Composable
private fun OnboardingScreen(viewModel: HermitViewModel) {
    val context = LocalContext.current
    var username by remember { mutableStateOf("") }
    var restorePassword by remember { mutableStateOf("") }
    var pendingBytes by remember { mutableStateOf<ByteArray?>(null) }

    val restorePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) {
            pendingBytes = context.contentResolver.openInputStream(uri)?.use { it.readBytes() }
        }
    }

    Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
        Surface(
            shape = RoundedCornerShape(28.dp),
            color = HermitColors.Surface,
            tonalElevation = 6.dp,
            modifier = Modifier
                .padding(24.dp)
                .fillMaxWidth()
                .border(1.dp, HermitColors.Border, RoundedCornerShape(28.dp))
        ) {
            Column(
                modifier = Modifier.padding(24.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(14.dp)
            ) {
                CreatorHammerBlockCanvas(modifier = Modifier.size(56.dp))
                Text("HERMIT", color = HermitColors.TextPrimary, fontFamily = HermitMono, fontSize = 24.sp, fontWeight = FontWeight.Bold)
                Text("Material 3 Expressive · Ed25519 · E2EE", color = HermitColors.TextSecondary, fontFamily = HermitMono, fontSize = 11.sp)

                OutlinedTextField(
                    value = username,
                    onValueChange = { username = it },
                    label = { Text("Username") },
                    singleLine = true,
                    shape = RoundedCornerShape(16.dp),
                    modifier = Modifier.fillMaxWidth()
                )

                Button(
                    onClick = { viewModel.openOrCreateIdentity(username) },
                    enabled = username.trim().length >= 2,
                    shape = RoundedCornerShape(50),
                    colors = ButtonDefaults.buttonColors(containerColor = HermitColors.Purple),
                    modifier = Modifier.fillMaxWidth().height(50.dp)
                ) {
                    Text("Generate Ed25519 Identity", fontWeight = FontWeight.SemiBold)
                }

                TextButton(onClick = { restorePicker.launch(arrayOf("*/*")) }) {
                    Text("Restore .hermit Encrypted Backup", color = HermitColors.PurpleLight)
                }

                if (pendingBytes != null) {
                    OutlinedTextField(
                        value = restorePassword,
                        onValueChange = { restorePassword = it },
                        label = { Text("Backup password") },
                        visualTransformation = PasswordVisualTransformation(),
                        shape = RoundedCornerShape(16.dp),
                        modifier = Modifier.fillMaxWidth()
                    )
                    Button(
                        onClick = { pendingBytes?.let { viewModel.restoreBackup(it, restorePassword) } },
                        shape = RoundedCornerShape(50),
                        colors = ButtonDefaults.buttonColors(containerColor = HermitColors.Purple)
                    ) {
                        Text("Decrypt & Restore")
                    }
                }

                viewModel.errorBanner?.let {
                    Text(it, color = HermitColors.Crimson, fontFamily = HermitMono, fontSize = 11.sp)
                }
            }
        }
    }
}

@Composable
private fun WorkspaceScreen(viewModel: HermitViewModel) {
    val drawerState = rememberDrawerState(DrawerValue.Closed)
    val scope = rememberCoroutineScope()
    val context = LocalContext.current

    var selectedTab by remember { mutableIntStateOf(0) }
    var showCreateRoom by remember { mutableStateOf(false) }
    var showJoinUri by remember { mutableStateOf(false) }
    var showNewDm by remember { mutableStateOf(false) }
    var showSettings by remember { mutableStateOf(false) }
    var replyPrefix by remember { mutableStateOf<String?>(null) }
    var draft by remember { mutableStateOf("") }

    fun shareInviteUri(uri: String, roomName: String) {
        val shareIntent = Intent(Intent.ACTION_SEND).apply {
            type = "text/plain"
            putExtra(Intent.EXTRA_SUBJECT, "Join $roomName on Hermit")
            putExtra(Intent.EXTRA_TEXT, uri)
        }
        context.startActivity(Intent.createChooser(shareIntent, "Share Hermit Invite"))
    }

    ModalNavigationDrawer(
        drawerState = drawerState,
        drawerContent = {
            ModalDrawerSheet(
                drawerContainerColor = HermitColors.Surface,
                drawerShape = RoundedCornerShape(topEnd = 28.dp, bottomEnd = 28.dp)
            ) {
                Column(modifier = Modifier.fillMaxSize().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween, modifier = Modifier.fillMaxWidth()) {
                        Text("HERMIT", color = HermitColors.Purple, fontFamily = HermitMono, fontWeight = FontWeight.Bold, fontSize = 16.sp)
                        Box(modifier = Modifier.size(9.dp).clip(CircleShape).background(if (viewModel.isConnected) Color.Green else HermitColors.TextSecondary))
                    }

                    viewModel.identity?.let { id ->
                        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                            Text(id.handle, color = HermitColors.TextPrimary, fontFamily = HermitMono, fontSize = 12.sp)
                            if (id.badge == UserBadge.CREATOR) CreatorBadgePill()
                        }
                    }

                    HorizontalDivider(color = HermitColors.Border)

                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        Button(
                            onClick = { showCreateRoom = true },
                            shape = RoundedCornerShape(50),
                            colors = ButtonDefaults.buttonColors(containerColor = HermitColors.SurfaceElevated),
                            modifier = Modifier.weight(1f)
                        ) {
                            Icon(Icons.Default.Add, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Room", fontSize = 12.sp)
                        }
                        Button(
                            onClick = { showJoinUri = true },
                            shape = RoundedCornerShape(50),
                            colors = ButtonDefaults.buttonColors(containerColor = HermitColors.SurfaceElevated),
                            modifier = Modifier.weight(1f)
                        ) {
                            Icon(Icons.Default.Link, contentDescription = null, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(4.dp))
                            Text("Join", fontSize = 12.sp)
                        }
                    }

                    LazyColumn(modifier = Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        items(viewModel.rooms, key = { it.roomId }) { room ->
                            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                                Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                                    Text(room.name.uppercase(), color = HermitColors.TextSecondary, fontFamily = HermitMono, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                                    IconButton(
                                        onClick = { shareInviteUri(room.inviteUri, room.name) },
                                        modifier = Modifier.size(28.dp)
                                    ) {
                                        Icon(Icons.Default.Share, contentDescription = "Share Invite", tint = HermitColors.Purple, modifier = Modifier.size(16.dp))
                                    }
                                }
                                viewModel.channelsForRoom(room.roomId).forEach { ch ->
                                    DrawerChannelPill(
                                        ch = ch,
                                        selected = viewModel.selectedChannel?.channelId == ch.channelId,
                                        voiceActive = viewModel.activeVoiceChannelId == ch.channelId,
                                        onClick = {
                                            if (ch.kind == ChannelKind.VOICE) viewModel.toggleVoiceChannel(ch)
                                            else viewModel.selectChannel(ch)
                                            scope.launch { drawerState.close() }
                                        }
                                    )
                                }
                            }
                        }

                        item {
                            Row(modifier = Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween, verticalAlignment = Alignment.CenterVertically) {
                                Text("DIRECT MESSAGES", color = HermitColors.TextSecondary, fontFamily = HermitMono, fontSize = 11.sp, fontWeight = FontWeight.Bold)
                                IconButton(onClick = { showNewDm = true }, modifier = Modifier.size(26.dp)) {
                                    Icon(Icons.Default.Add, contentDescription = "New DM", tint = HermitColors.TextSecondary, modifier = Modifier.size(16.dp))
                                }
                            }
                        }

                        items(viewModel.dmChannels, key = { it.channelId }) { dm ->
                            DrawerChannelPill(
                                ch = dm,
                                selected = viewModel.selectedChannel?.channelId == dm.channelId,
                                voiceActive = false,
                                onClick = {
                                    viewModel.selectChannel(dm)
                                    scope.launch { drawerState.close() }
                                }
                            )
                        }
                    }

                    HorizontalDivider(color = HermitColors.Border)

                    Button(
                        onClick = {
                            viewModel.openCreatorBugReportDm()
                            scope.launch { drawerState.close() }
                        },
                        shape = RoundedCornerShape(50),
                        colors = ButtonDefaults.buttonColors(containerColor = HermitColors.SurfaceElevated),
                        modifier = Modifier.fillMaxWidth()
                    ) {
                        Icon(Icons.Default.BugReport, contentDescription = null, tint = HermitColors.Purple, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Report Bug / DM #0001", fontSize = 12.sp)
                    }
                }
            }
        }
    ) {
        Scaffold(
            containerColor = HermitColors.Background,
            topBar = {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .background(HermitColors.Surface)
                        .padding(horizontal = 10.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically
                ) {
                    IconButton(onClick = { scope.launch { drawerState.open() } }) {
                        Icon(Icons.Default.Menu, contentDescription = "Rooms", tint = HermitColors.TextPrimary)
                    }
                    Text(
                        text = viewModel.selectedChannel?.let { if (it.kind == ChannelKind.TEXT) "# ${it.name}" else it.name } ?: "Hermit",
                        color = HermitColors.TextPrimary,
                        fontWeight = FontWeight.SemiBold,
                        fontSize = 16.sp,
                        modifier = Modifier.weight(1f)
                    )
                    if (viewModel.activeVoiceChannelId != null) {
                        TextButton(onClick = { viewModel.disconnectVoice() }) {
                            Text("Leave P2P", color = HermitColors.Crimson, fontFamily = HermitMono, fontSize = 11.sp)
                        }
                    }
                }
            },
            bottomBar = {
                // Expressive pill-shaped Material 3 NavigationBar
                NavigationBar(
                    containerColor = HermitColors.Surface,
                    tonalElevation = 4.dp
                ) {
                    NavigationBarItem(
                        selected = selectedTab == 0,
                        onClick = { selectedTab = 0 },
                        icon = { Icon(Icons.Default.ChatBubble, contentDescription = "Chat") },
                        label = { Text("Chat") },
                        colors = NavigationBarItemDefaults.colors(
                            selectedIconColor = HermitColors.Purple,
                            indicatorColor = HermitColors.Purple.copy(alpha = 0.22f)
                        )
                    )
                    NavigationBarItem(
                        selected = selectedTab == 1,
                        onClick = { selectedTab = 1 },
                        icon = { Icon(Icons.Default.GraphicEq, contentDescription = "Voice Mesh") },
                        label = { Text("Voice Mesh") },
                        colors = NavigationBarItemDefaults.colors(
                            selectedIconColor = HermitColors.Purple,
                            indicatorColor = HermitColors.Purple.copy(alpha = 0.22f)
                        )
                    )
                    NavigationBarItem(
                        selected = selectedTab == 2,
                        onClick = { showSettings = true },
                        icon = { Icon(Icons.Default.Settings, contentDescription = "Settings") },
                        label = { Text("Settings") },
                        colors = NavigationBarItemDefaults.colors(
                            selectedIconColor = HermitColors.Purple,
                            indicatorColor = HermitColors.Purple.copy(alpha = 0.22f)
                        )
                    )
                }
            }
        ) { padding ->
            Column(modifier = Modifier.fillMaxSize().padding(padding)) {
                viewModel.errorBanner?.let { err ->
                    Text(err, color = HermitColors.Crimson, fontFamily = HermitMono, fontSize = 11.sp, modifier = Modifier.fillMaxWidth().background(HermitColors.Crimson.copy(alpha = 0.14f)).padding(10.dp).clickable { viewModel.errorBanner = null })
                }
                viewModel.statusBanner?.let { info ->
                    Text(info, color = HermitColors.PurpleLight, fontFamily = HermitMono, fontSize = 11.sp, modifier = Modifier.fillMaxWidth().background(HermitColors.Purple.copy(alpha = 0.14f)).padding(10.dp).clickable { viewModel.statusBanner = null })
                }

                if (selectedTab == 1) {
                    VoiceMeshTab(viewModel)
                } else {
                    LazyColumn(
                        modifier = Modifier.weight(1f).fillMaxWidth().padding(horizontal = 12.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp)
                    ) {
                        item { Spacer(Modifier.height(4.dp)) }
                        items(viewModel.messages, key = { it.id }) { msg ->
                            ExpressiveMessageBubble(
                                msg = msg,
                                onSwipeReply = {
                                    replyPrefix = "> ${msg.senderHandle}: ${msg.content}"
                                }
                            )
                        }
                        item { Spacer(Modifier.height(4.dp)) }
                    }

                    replyPrefix?.let { quote ->
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .background(HermitColors.SurfaceElevated)
                                .padding(horizontal = 12.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically
                        ) {
                            Icon(Icons.AutoMirrored.Filled.Reply, contentDescription = null, tint = HermitColors.Purple, modifier = Modifier.size(16.dp))
                            Spacer(Modifier.width(6.dp))
                            Text(quote, color = HermitColors.TextSecondary, fontFamily = HermitMono, fontSize = 11.sp, maxLines = 1, modifier = Modifier.weight(1f))
                            IconButton(onClick = { replyPrefix = null }, modifier = Modifier.size(22.dp)) {
                                Icon(Icons.Default.Close, contentDescription = "Clear", tint = HermitColors.TextSecondary, modifier = Modifier.size(14.dp))
                            }
                        }
                    }

                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .background(HermitColors.Surface)
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp)
                    ) {
                        OutlinedTextField(
                            value = draft,
                            onValueChange = { draft = it },
                            enabled = viewModel.zaWarudoRemaining == 0 && viewModel.selectedChannel != null,
                            shape = RoundedCornerShape(24.dp),
                            placeholder = {
                                Text(
                                    if (viewModel.zaWarudoRemaining > 0) "TIME FROZEN (${viewModel.zaWarudoRemaining}s)..."
                                    else "Message or /command...",
                                    fontSize = 13.sp
                                )
                            },
                            modifier = Modifier.weight(1f),
                            singleLine = true
                        )
                        IconButton(
                            onClick = {
                                val body = draft.trim()
                                if (body.isNotEmpty()) {
                                    val full = replyPrefix?.let { "$it\n$body" } ?: body
                                    draft = ""
                                    replyPrefix = null
                                    viewModel.sendMessage(full)
                                }
                            },
                            enabled = draft.isNotBlank() && viewModel.zaWarudoRemaining == 0,
                            modifier = Modifier
                                .size(46.dp)
                                .clip(CircleShape)
                                .background(HermitColors.Purple)
                        ) {
                            Icon(Icons.AutoMirrored.Filled.Send, contentDescription = "Send", tint = Color.White)
                        }
                    }
                }
            }
        }
    }

    if (showCreateRoom) {
        CreateRoomDialog(viewModel, onShare = { uri, name -> shareInviteUri(uri, name) }) { showCreateRoom = false }
    }
    if (showJoinUri) {
        JoinInviteDialog(viewModel) { showJoinUri = false }
    }
    if (showNewDm) {
        StartDmDialog(viewModel) { showNewDm = false }
    }
    if (showSettings) {
        SettingsDialog(viewModel) { showSettings = false }
    }
}

@Composable
private fun VoiceMeshTab(viewModel: HermitViewModel) {
    val voiceChannels = viewModel.channels.filter { it.kind == ChannelKind.VOICE }
    Column(
        modifier = Modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp)
    ) {
        Text("Unlimited P2P Mesh Voice", color = HermitColors.TextPrimary, fontSize = 18.sp, fontWeight = FontWeight.Bold)
        Text("Signaled via Supabase Realtime · Google free STUN", color = HermitColors.TextSecondary, fontFamily = HermitMono, fontSize = 11.sp)

        if (voiceChannels.isEmpty()) {
            Text("Create or join a room to access voice channels.", color = HermitColors.TextSecondary, fontSize = 13.sp)
        } else {
            voiceChannels.forEach { ch ->
                val active = viewModel.activeVoiceChannelId == ch.channelId
                Surface(
                    shape = RoundedCornerShape(20.dp),
                    color = if (active) HermitColors.Purple.copy(alpha = 0.2f) else HermitColors.Surface,
                    modifier = Modifier
                        .fillMaxWidth()
                        .border(1.dp, if (active) HermitColors.Purple else HermitColors.Border, RoundedCornerShape(20.dp))
                        .clickable { viewModel.toggleVoiceChannel(ch) }
                ) {
                    Row(modifier = Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.SpaceBetween) {
                        Text("🔊 ${ch.name}", color = HermitColors.TextPrimary, fontWeight = FontWeight.SemiBold)
                        Text(if (active) "CONNECTED (${viewModel.voicePeers.size} peers)" else "JOIN MESH", color = HermitColors.PurpleLight, fontFamily = HermitMono, fontSize = 11.sp)
                    }
                }
            }
        }
    }
}

@Composable
private fun DrawerChannelPill(ch: ChannelInfo, selected: Boolean, voiceActive: Boolean, onClick: () -> Unit) {
    val prefix = when (ch.kind) {
        ChannelKind.TEXT -> "#"
        ChannelKind.VOICE -> "🔊"
        ChannelKind.DM -> "@"
    }
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(50))
            .background(if (selected) HermitColors.Purple.copy(alpha = 0.22f) else Color.Transparent)
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically
    ) {
        Text("$prefix ${ch.name}", color = if (selected) HermitColors.TextPrimary else HermitColors.TextSecondary, fontSize = 14.sp, fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Normal)
        if (voiceActive) {
            Text("P2P", color = HermitColors.Purple, fontFamily = HermitMono, fontSize = 10.sp, fontWeight = FontWeight.Bold)
        }
    }
}

@Composable
private fun ExpressiveMessageBubble(msg: ChatMessage, onSwipeReply: () -> Unit) {
    var dragOffset by remember { mutableFloatStateOf(0f) }
    val animatedOffset by animateFloatAsState(
        targetValue = dragOffset,
        animationSpec = spring(
            dampingRatio = Spring.DampingRatioMediumBouncy,
            stiffness = Spring.StiffnessMedium
        ),
        label = "swipe_spring"
    )

    val borderColor = if (msg.senderBadge == UserBadge.CREATOR) HermitColors.Purple.copy(alpha = 0.6f) else HermitColors.Border
    val timestamp = msg.displayTimestamp ?: remember(msg.createdAtMs) {
        SimpleDateFormat("HH:mm:ss", Locale.US).format(Date(msg.createdAtMs))
    }

    Surface(
        shape = RoundedCornerShape(22.dp),
        color = HermitColors.Surface,
        tonalElevation = 2.dp,
        modifier = Modifier
            .fillMaxWidth()
            .offset { IntOffset(animatedOffset.roundToInt(), 0) }
            .animateContentSize(
                animationSpec = spring(
                    dampingRatio = Spring.DampingRatioMediumBouncy,
                    stiffness = Spring.StiffnessLow
                )
            )
            .draggable(
                orientation = Orientation.Horizontal,
                state = rememberDraggableState { delta ->
                    dragOffset = (dragOffset + delta).coerceIn(0f, 110f)
                },
                onDragStopped = {
                    if (dragOffset > 70f) {
                        onSwipeReply()
                    }
                    dragOffset = 0f
                }
            )
            .border(1.dp, borderColor, RoundedCornerShape(22.dp))
    ) {
        Column(modifier = Modifier.padding(14.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    msg.senderHandle,
                    color = if (msg.senderBadge == UserBadge.CREATOR) HermitColors.PurpleLight else HermitColors.TextPrimary,
                    fontFamily = HermitMono,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold
                )
                if (msg.senderBadge == UserBadge.CREATOR) {
                    CreatorBadgePill()
                }
                msg.eraBadge?.let { era ->
                    Text(
                        era,
                        color = HermitColors.Amber,
                        fontFamily = HermitMono,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier
                            .background(HermitColors.Amber.copy(alpha = 0.16f), RoundedCornerShape(50))
                            .padding(horizontal = 7.dp, vertical = 2.dp)
                    )
                }
                Spacer(Modifier.weight(1f))
                Text(timestamp, color = HermitColors.TextSecondary, fontFamily = HermitMono, fontSize = 10.sp)
            }
            Text(msg.content, color = HermitColors.TextPrimary, fontSize = 14.5.sp)
        }
    }
}

@Composable
private fun StandOverlays(viewModel: HermitViewModel) {
    if (viewModel.zaWarudoRemaining > 0) {
        val infinite = rememberInfiniteTransition(label = "zawarudo")
        val ringPhase by infinite.animateFloat(
            initialValue = 0f,
            targetValue = 1f,
            animationSpec = infiniteRepeatable(tween(1100, easing = LinearEasing)),
            label = "ring"
        )
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(Color.Black.copy(alpha = 0.58f)),
            contentAlignment = Alignment.Center
        ) {
            Canvas(modifier = Modifier.fillMaxSize()) {
                val r = size.maxDimension * 0.45f * ringPhase
                drawCircle(
                    color = HermitColors.Purple.copy(alpha = (1f - ringPhase) * 0.65f),
                    radius = r,
                    center = Offset(size.width / 2f, size.height / 2f),
                    style = Stroke(width = 6f)
                )
            }
            Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text("ZA WARUDO", color = Color.White, fontFamily = HermitMono, fontSize = 28.sp, fontWeight = FontWeight.Black)
                Text("STOPPED BY ${viewModel.zaWarudoInvoker.uppercase()}", color = HermitColors.PurpleLight, fontFamily = HermitMono, fontSize = 11.sp)
                Text("${viewModel.zaWarudoRemaining}s", color = Color.White, fontFamily = HermitMono, fontSize = 44.sp, fontWeight = FontWeight.Bold)
            }
        }
    }

    if (viewModel.kingCrimsonFlash) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(HermitColors.Crimson.copy(alpha = 0.30f))
                .graphicsLayer { alpha = 0.95f },
            contentAlignment = Alignment.Center
        ) {
            Column(horizontalAlignment = Alignment.CenterHorizontally) {
                Text("KING CRIMSON", color = HermitColors.Crimson, fontFamily = HermitMono, fontSize = 26.sp, fontWeight = FontWeight.Black)
                Text("TIME ERASED", color = Color.White, fontFamily = HermitMono, fontSize = 12.sp)
            }
        }
    }

    if (viewModel.menacingActive) {
        Box(modifier = Modifier.fillMaxSize().padding(24.dp)) {
            Text("ゴゴゴゴ", color = HermitColors.Purple, fontSize = 38.sp, fontWeight = FontWeight.Black, modifier = Modifier.align(Alignment.TopStart))
            Text("ゴゴゴゴ", color = HermitColors.PurpleLight, fontSize = 44.sp, fontWeight = FontWeight.Black, modifier = Modifier.align(Alignment.BottomEnd))
        }
    }
}

@Composable
private fun CreateRoomDialog(
    viewModel: HermitViewModel,
    onShare: (String, String) -> Unit,
    onDismiss: () -> Unit
) {
    var name by remember { mutableStateOf("") }
    var inviteUri by remember { mutableStateOf<String?>(null) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Create Encrypted Room") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(value = name, onValueChange = { name = it }, label = { Text("Room name") })
                inviteUri?.let { uri ->
                    Text(uri, fontFamily = HermitMono, fontSize = 11.sp, color = HermitColors.PurpleLight)
                    Button(onClick = { onShare(uri, name) }) {
                        Icon(Icons.Default.Share, contentDescription = null, modifier = Modifier.size(16.dp))
                        Spacer(Modifier.width(6.dp))
                        Text("Share Invite Sheet")
                    }
                }
            }
        },
        confirmButton = {
            Button(onClick = { viewModel.createRoom(name) { inviteUri = it } }) { Text("Create") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Close") } }
    )
}

@Composable
private fun JoinInviteDialog(viewModel: HermitViewModel, onDismiss: () -> Unit) {
    var uri by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Join hermit://join Link") },
        text = { OutlinedTextField(value = uri, onValueChange = { uri = it }, label = { Text("Invite URI") }) },
        confirmButton = {
            Button(onClick = { viewModel.joinInvite(uri); onDismiss() }) { Text("Join") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } }
    )
}

@Composable
private fun StartDmDialog(viewModel: HermitViewModel, onDismiss: () -> Unit) {
    var handle by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Start 1-on-1 DM") },
        text = { OutlinedTextField(value = handle, onValueChange = { handle = it }, label = { Text("username#tag") }) },
        confirmButton = {
            Button(onClick = { viewModel.startDm(handle); onDismiss() }) { Text("Open DM") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("Cancel") } }
    )
}

@Composable
private fun SettingsDialog(viewModel: HermitViewModel, onDismiss: () -> Unit) {
    val context = LocalContext.current
    var supabaseUrl by remember { mutableStateOf(viewModel.backendConfig.supabaseUrl) }
    var supabaseKey by remember { mutableStateOf(viewModel.backendConfig.supabaseAnonKey) }
    var customStunText by remember { mutableStateOf(viewModel.backendConfig.customStunServers.joinToString(", ")) }
    var backupPass by remember { mutableStateOf("") }

    val exportLauncher = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/octet-stream")) { uri ->
        if (uri != null) {
            val bytes = viewModel.exportHermitBackup(backupPass) ?: return@rememberLauncherForActivityResult
            context.contentResolver.openOutputStream(uri)?.use { it.write(bytes) }
            viewModel.statusBanner = "Exported .hermit encrypted backup"
        }
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Settings & .hermit Backup") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(value = supabaseUrl, onValueChange = { supabaseUrl = it }, label = { Text("Custom Supabase URL") })
                OutlinedTextField(value = supabaseKey, onValueChange = { supabaseKey = it }, label = { Text("Custom Supabase Anon Key") })
                OutlinedTextField(
                    value = customStunText,
                    onValueChange = { customStunText = it },
                    label = { Text("Custom STUN URLs (blank = Google STUN)") }
                )
                Button(onClick = {
                    val stunList = customStunText.split(",").map { it.trim() }.filter { it.isNotEmpty() }
                    viewModel.saveBackendConfig(
                        viewModel.backendConfig.copy(
                            supabaseUrl = supabaseUrl,
                            supabaseAnonKey = supabaseKey,
                            customStunServers = stunList
                        )
                    )
                }) { Text("Save Server Config") }

                HorizontalDivider(color = HermitColors.Border)
                Text("History Retention", fontFamily = HermitMono, fontSize = 11.sp)
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    RetentionPolicy.entries.forEach { policy ->
                        TextButton(onClick = { viewModel.updateRetention(policy) }) {
                            Text(
                                policy.name,
                                color = if (viewModel.retentionPolicy == policy) HermitColors.Purple else HermitColors.TextSecondary,
                                fontSize = 11.sp
                            )
                        }
                    }
                }
                TextButton(onClick = { viewModel.wipeLocalHistory() }) {
                    Text("Wipe Local History", color = HermitColors.Crimson)
                }

                HorizontalDivider(color = HermitColors.Border)
                OutlinedTextField(
                    value = backupPass,
                    onValueChange = { backupPass = it },
                    label = { Text("Backup Password") },
                    visualTransformation = PasswordVisualTransformation()
                )
                Button(
                    onClick = { exportLauncher.launch("identity.hermit") },
                    enabled = backupPass.isNotEmpty()
                ) { Text("Export .hermit Archive") }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Done") } }
    )
}
