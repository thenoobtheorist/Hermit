package com.thenoobtheorist.hermit

import android.app.Application
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import org.webrtc.AudioTrack
import org.webrtc.DataChannel
import org.webrtc.IceCandidate
import org.webrtc.MediaConstraints
import org.webrtc.MediaStream
import org.webrtc.PeerConnection
import org.webrtc.PeerConnectionFactory
import org.webrtc.RtpReceiver
import org.webrtc.SdpObserver
import org.webrtc.SessionDescription
import uniffi.hermit_core.BackendConfig
import uniffi.hermit_core.ChannelInfo
import uniffi.hermit_core.ChannelKind
import uniffi.hermit_core.ChatMessage
import uniffi.hermit_core.DeviceIdentity
import uniffi.hermit_core.HermitClient
import uniffi.hermit_core.MessageListener
import uniffi.hermit_core.P2pMeshConfig
import uniffi.hermit_core.RetentionPolicy
import uniffi.hermit_core.SavedRoom
import uniffi.hermit_core.SlashCommand
import uniffi.hermit_core.StandEffect
import uniffi.hermit_core.WebRtcSignal
import uniffi.hermit_core.WebRtcSignalKind
import uniffi.hermit_core.WebRtcSignalListener
import uniffi.hermit_core.defaultBackendConfig
import uniffi.hermit_core.parseSlashCommand
import java.io.File

class HermitViewModel(application: Application) : AndroidViewModel(application) {
    private val dbPath = File(application.filesDir, "hermit.db").absolutePath

    var client by mutableStateOf<HermitClient?>(null)
        private set
    var identity by mutableStateOf<DeviceIdentity?>(null)
        private set
    var rooms by mutableStateOf<List<SavedRoom>>(emptyList())
        private set
    var channels by mutableStateOf<List<ChannelInfo>>(emptyList())
        private set
    var dmChannels by mutableStateOf<List<ChannelInfo>>(emptyList())
        private set
    var selectedChannel by mutableStateOf<ChannelInfo?>(null)
        private set
    var messages by mutableStateOf<List<ChatMessage>>(emptyList())
        private set

    var backendConfig by mutableStateOf(defaultBackendConfig())
    var retentionPolicy by mutableStateOf(RetentionPolicy.FOREVER)
        private set
    var connectionStatus by mutableStateOf("Offline")
        private set
    var isConnected by mutableStateOf(false)
        private set
    var statusBanner by mutableStateOf<String?>(null)
    var errorBanner by mutableStateOf<String?>(null)

    // Stand effect states
    var zaWarudoRemaining by mutableIntStateOf(0)
        private set
    var zaWarudoInvoker by mutableStateOf("")
        private set
    var kingCrimsonFlash by mutableStateOf(false)
        private set
    var menacingActive by mutableStateOf(false)
        private set

    // Unlimited P2P Mesh WebRTC voice/video state
    var activeVoiceChannelId by mutableStateOf<String?>(null)
        private set
    var voicePeers by mutableStateOf<List<String>>(emptyList())
        private set

    private var peerFactory: PeerConnectionFactory? = null
    private var localAudioTrack: AudioTrack? = null
    private val meshPeers = mutableMapOf<String, PeerConnection>()
    private var activeMeshConfig: P2pMeshConfig? = null
    private var zaWarudoJob: Job? = null

    init {
        if (File(dbPath).exists()) {
            runCatching { openOrCreateIdentity("hermituser") }
        }
    }

    fun openOrCreateIdentity(username: String) {
        runCatching {
            val c = HermitClient(dbPath = dbPath, username = username, config = null)
            bindClient(c)
        }.onFailure { errorBanner = it.message }
    }

    fun restoreBackup(backupBytes: ByteArray, password: String) {
        runCatching {
            val c = HermitClient.restoreFromBackup(
                dbPath = dbPath,
                backupBytes = backupBytes,
                password = password,
                config = null
            )
            bindClient(c)
            statusBanner = "Restored .hermit backup for ${c.getIdentity().handle}"
        }.onFailure { errorBanner = it.message }
    }

    private fun bindClient(c: HermitClient) {
        client = c
        identity = c.getIdentity()
        backendConfig = c.getBackendConfig()
        retentionPolicy = runCatching { c.getRetentionPolicy() }.getOrDefault(RetentionPolicy.FOREVER)
        refreshWorkspace()
        viewModelScope.launch(Dispatchers.IO) {
            runCatching { c.registerProfile() }
        }
    }

    fun refreshWorkspace() {
        val c = client ?: return
        rooms = runCatching { c.listSavedRooms() }.getOrDefault(emptyList())
        val all = runCatching { c.listAllChannels() }.getOrDefault(emptyList())
        dmChannels = all.filter { it.kind == ChannelKind.DM }
        channels = all.filter { it.kind != ChannelKind.DM }
        if (selectedChannel == null) {
            val first = channels.firstOrNull() ?: dmChannels.firstOrNull()
            if (first != null) selectChannel(first)
        } else {
            selectedChannel?.let { loadHistory(it.channelId) }
        }
    }

    fun channelsForRoom(roomId: String): List<ChannelInfo> =
        channels.filter { it.roomId == roomId }

    fun selectChannel(ch: ChannelInfo) {
        selectedChannel = ch
        loadHistory(ch.channelId)
        val c = client ?: return
        runCatching {
            c.connectRealtime(
                channelId = ch.channelId,
                listener = object : MessageListener {
                    override fun onMessage(message: ChatMessage) {
                        viewModelScope.launch(Dispatchers.Main) {
                            if (selectedChannel?.channelId == message.channelId &&
                                messages.none { it.id == message.id }
                            ) {
                                messages = messages + message
                            }
                        }
                    }

                    override fun onStandEffect(effect: StandEffect) {
                        viewModelScope.launch(Dispatchers.Main) {
                            handleStandEffect(effect)
                        }
                    }

                    override fun onConnectionState(connected: Boolean, status: String) {
                        viewModelScope.launch(Dispatchers.Main) {
                            isConnected = connected
                            connectionStatus = status
                        }
                    }

                    override fun onError(message: String) {
                        viewModelScope.launch(Dispatchers.Main) {
                            errorBanner = message
                        }
                    }
                }
            )
        }.onFailure { errorBanner = it.message }
    }

    private fun loadHistory(channelId: String) {
        val c = client ?: return
        messages = runCatching { c.loadHistory(channelId = channelId, limit = 200u) }
            .getOrDefault(emptyList())
    }

    fun sendMessage(text: String) {
        val c = client ?: return
        val ch = selectedChannel ?: return
        if (zaWarudoRemaining > 0) {
            errorBanner = "Chat frozen by ZA WARUDO!"
            return
        }
        viewModelScope.launch(Dispatchers.IO) {
            runCatching {
                val msg = c.sendMessage(channelId = ch.channelId, text = text)
                val cmd = parseSlashCommand(input = text)
                viewModelScope.launch(Dispatchers.Main) {
                    if (messages.none { it.id == msg.id }) {
                        messages = messages + msg
                    }
                    if (cmd != null) {
                        triggerLocalStandPreview(cmd, msg.senderHandle)
                    }
                }
            }.onFailure { err ->
                viewModelScope.launch(Dispatchers.Main) { errorBanner = err.message }
            }
        }
    }

    fun createRoom(name: String, onCreated: (String) -> Unit) {
        val c = client ?: return
        viewModelScope.launch(Dispatchers.IO) {
            runCatching { c.createRoom(name = name) }
                .onSuccess { created ->
                    viewModelScope.launch(Dispatchers.Main) {
                        refreshWorkspace()
                        created.channels.firstOrNull()?.let { selectChannel(it) }
                        statusBanner = "Created room '${created.room.name}'"
                        onCreated(created.inviteLink.uri)
                    }
                }
                .onFailure { err ->
                    viewModelScope.launch(Dispatchers.Main) { errorBanner = err.message }
                }
        }
    }

    fun handleIncomingUri(uri: Uri?) {
        val raw = uri?.toString() ?: return
        if (raw.startsWith("hermit://join")) {
            joinInvite(raw)
        }
    }

    fun joinInvite(uri: String) {
        val c = client ?: return
        viewModelScope.launch(Dispatchers.IO) {
            runCatching { c.joinRoomByInvite(inviteUri = uri) }
                .onSuccess { room ->
                    viewModelScope.launch(Dispatchers.Main) {
                        refreshWorkspace()
                        channelsForRoom(room.roomId).firstOrNull()?.let { selectChannel(it) }
                        statusBanner = "Joined E2EE room '${room.name}'"
                    }
                }
                .onFailure { err ->
                    viewModelScope.launch(Dispatchers.Main) { errorBanner = err.message }
                }
        }
    }

    fun startDm(handle: String) {
        val c = client ?: return
        viewModelScope.launch(Dispatchers.IO) {
            runCatching { c.startDm(targetHandle = handle) }
                .onSuccess { ch ->
                    viewModelScope.launch(Dispatchers.Main) {
                        refreshWorkspace()
                        selectChannel(ch)
                    }
                }
                .onFailure { err ->
                    viewModelScope.launch(Dispatchers.Main) { errorBanner = err.message }
                }
        }
    }

    fun openCreatorBugReportDm() {
        val c = client ?: return
        viewModelScope.launch(Dispatchers.IO) {
            runCatching { c.openCreatorBugReportDm() }
                .onSuccess { ch ->
                    viewModelScope.launch(Dispatchers.Main) {
                        refreshWorkspace()
                        selectChannel(ch)
                        statusBanner = "Opened direct DM to thenoobtheorist#0001"
                    }
                }
                .onFailure { err ->
                    viewModelScope.launch(Dispatchers.Main) { errorBanner = err.message }
                }
        }
    }

    // MARK: - Unlimited P2P Mesh WebRTC (Supabase Realtime Signaling + Google Free STUN)
    fun toggleVoiceChannel(channel: ChannelInfo) {
        if (activeVoiceChannelId == channel.channelId) {
            disconnectVoice()
            return
        }
        disconnectVoice()
        val c = client ?: return
        val meshCfg = c.getP2pMeshConfig(channelId = channel.channelId)
        activeMeshConfig = meshCfg
        ensureWebRtcFactory(meshCfg)

        runCatching {
            c.connectWebrtcSignaling(
                channelId = channel.channelId,
                listener = object : WebRtcSignalListener {
                    override fun onSignal(signal: WebRtcSignal) {
                        viewModelScope.launch(Dispatchers.Main) {
                            handleWebRtcSignal(signal)
                        }
                    }

                    override fun onSignalingState(connected: Boolean, status: String) {
                        viewModelScope.launch(Dispatchers.Main) {
                            statusBanner = status
                            if (!connected) activeVoiceChannelId = null
                        }
                    }

                    override fun onError(message: String) {
                        viewModelScope.launch(Dispatchers.Main) { errorBanner = message }
                    }
                }
            )
            activeVoiceChannelId = channel.channelId
            statusBanner = "Joined P2P Mesh voice #${channel.name} (Google STUN)"
        }.onFailure { errorBanner = it.message }
    }

    fun disconnectVoice() {
        val chId = activeVoiceChannelId
        if (chId != null) {
            runCatching {
                client?.sendWebrtcSignal(
                    channelId = chId,
                    toPubkey = null,
                    kind = WebRtcSignalKind.LEAVE,
                    sdp = null,
                    candidate = null,
                    sdpMid = null,
                    sdpMLineIndex = null
                )
            }
            client?.disconnectWebrtcSignaling()
        }
        meshPeers.values.forEach { it.close() }
        meshPeers.clear()
        localAudioTrack?.dispose()
        localAudioTrack = null
        activeMeshConfig = null
        voicePeers = emptyList()
        activeVoiceChannelId = null
    }

    private fun ensureWebRtcFactory(meshCfg: P2pMeshConfig) {
        if (peerFactory == null) {
            PeerConnectionFactory.initialize(
                PeerConnectionFactory.InitializationOptions.builder(getApplication()).createInitializationOptions()
            )
            peerFactory = PeerConnectionFactory.builder().createPeerConnectionFactory()
        }
        val factory = peerFactory ?: return
        val audioSource = factory.createAudioSource(MediaConstraints())
        localAudioTrack = factory.createAudioTrack("hermit_audio_${meshCfg.localPubkey.take(8)}", audioSource)
    }

    private fun ensurePeerConnection(peerPubkey: String, meshCfg: P2pMeshConfig): PeerConnection? {
        meshPeers[peerPubkey]?.let { return it }
        val factory = peerFactory ?: return null
        val iceServers = meshCfg.iceServers.map { cfg ->
            PeerConnection.IceServer.builder(cfg.urls).createIceServer()
        }
        val rtcConfig = PeerConnection.RTCConfiguration(iceServers).apply {
            sdpSemantics = PeerConnection.SdpSemantics.UNIFIED_PLAN
        }
        val pc = factory.createPeerConnection(rtcConfig, object : PeerConnection.Observer {
            override fun onIceCandidate(candidate: IceCandidate) {
                viewModelScope.launch(Dispatchers.IO) {
                    runCatching {
                        client?.sendWebrtcSignal(
                            channelId = meshCfg.channelId,
                            toPubkey = peerPubkey,
                            kind = WebRtcSignalKind.ICE_CANDIDATE,
                            sdp = null,
                            candidate = candidate.sdp,
                            sdpMid = candidate.sdpMid,
                            sdpMLineIndex = candidate.sdpMLineIndex
                        )
                    }
                }
            }

            override fun onSignalingChange(newState: PeerConnection.SignalingState?) {}
            override fun onIceConnectionChange(newState: PeerConnection.IceConnectionState?) {}
            override fun onIceConnectionReceivingChange(receiving: Boolean) {}
            override fun onIceGatheringChange(newState: PeerConnection.IceGatheringState?) {}
            override fun onIceCandidatesRemoved(candidates: Array<out IceCandidate>?) {}
            override fun onAddStream(stream: MediaStream?) {}
            override fun onRemoveStream(stream: MediaStream?) {}
            override fun onDataChannel(dataChannel: DataChannel?) {}
            override fun onRenegotiationNeeded() {}
            override fun onAddTrack(receiver: RtpReceiver?, streams: Array<out MediaStream>?) {}
        }) ?: return null

        localAudioTrack?.let { pc.addTrack(it, listOf("hermit_mesh")) }
        meshPeers[peerPubkey] = pc
        return pc
    }

    private fun handleWebRtcSignal(signal: WebRtcSignal) {
        val meshCfg = activeMeshConfig ?: return
        if (signal.channelId != meshCfg.channelId) return

        when (signal.kind) {
            WebRtcSignalKind.JOIN -> {
                if (signal.fromHandle !in voicePeers) {
                    voicePeers = voicePeers + signal.fromHandle
                }
                val pc = ensurePeerConnection(signal.fromPubkey, meshCfg) ?: return
                if (meshCfg.localPubkey < signal.fromPubkey) {
                    pc.createOffer(object : SdpObserverAdapter() {
                        override fun onCreateSuccess(sdp: SessionDescription) {
                            pc.setLocalDescription(SdpObserverAdapter(), sdp)
                            viewModelScope.launch(Dispatchers.IO) {
                                runCatching {
                                    client?.sendWebrtcSignal(
                                        channelId = meshCfg.channelId,
                                        toPubkey = signal.fromPubkey,
                                        kind = WebRtcSignalKind.OFFER,
                                        sdp = sdp.description,
                                        candidate = null,
                                        sdpMid = null,
                                        sdpMLineIndex = null
                                    )
                                }
                            }
                        }
                    }, MediaConstraints())
                }
            }
            WebRtcSignalKind.LEAVE -> {
                voicePeers = voicePeers.filterNot { it == signal.fromHandle }
                meshPeers.remove(signal.fromPubkey)?.close()
            }
            WebRtcSignalKind.OFFER -> {
                val sdpText = signal.sdp ?: return
                val pc = ensurePeerConnection(signal.fromPubkey, meshCfg) ?: return
                pc.setRemoteDescription(object : SdpObserverAdapter() {
                    override fun onSetSuccess() {
                        pc.createAnswer(object : SdpObserverAdapter() {
                            override fun onCreateSuccess(answer: SessionDescription) {
                                pc.setLocalDescription(SdpObserverAdapter(), answer)
                                viewModelScope.launch(Dispatchers.IO) {
                                    runCatching {
                                        client?.sendWebrtcSignal(
                                            channelId = meshCfg.channelId,
                                            toPubkey = signal.fromPubkey,
                                            kind = WebRtcSignalKind.ANSWER,
                                            sdp = answer.description,
                                            candidate = null,
                                            sdpMid = null,
                                            sdpMLineIndex = null
                                        )
                                    }
                                }
                            }
                        }, MediaConstraints())
                    }
                }, SessionDescription(SessionDescription.Type.OFFER, sdpText))
            }
            WebRtcSignalKind.ANSWER -> {
                val sdpText = signal.sdp ?: return
                meshPeers[signal.fromPubkey]?.setRemoteDescription(
                    SdpObserverAdapter(),
                    SessionDescription(SessionDescription.Type.ANSWER, sdpText)
                )
            }
            WebRtcSignalKind.ICE_CANDIDATE -> {
                val cand = signal.candidate ?: return
                val idx = signal.sdpMLineIndex ?: return
                meshPeers[signal.fromPubkey]?.addIceCandidate(
                    IceCandidate(signal.sdpMid, idx, cand)
                )
            }
        }
    }

    fun saveBackendConfig(updated: BackendConfig) {
        val c = client ?: return
        runCatching {
            c.updateBackendConfig(config = updated)
            backendConfig = updated
            viewModelScope.launch(Dispatchers.IO) { runCatching { c.registerProfile() } }
            statusBanner = "Saved Supabase & P2P STUN settings"
        }.onFailure { errorBanner = it.message }
    }

    fun updateRetention(policy: RetentionPolicy) {
        val c = client ?: return
        runCatching {
            c.setRetentionPolicy(policy = policy)
            retentionPolicy = policy
            selectedChannel?.let { loadHistory(it.channelId) }
        }.onFailure { errorBanner = it.message }
    }

    fun wipeLocalHistory() {
        val c = client ?: return
        runCatching {
            c.wipeLocalHistory()
            messages = emptyList()
            statusBanner = "Local SQLite history wiped"
        }.onFailure { errorBanner = it.message }
    }

    fun exportHermitBackup(password: String): ByteArray? {
        val c = client ?: return null
        return runCatching { c.exportHermitBackup(password = password) }
            .onFailure { errorBanner = it.message }
            .getOrNull()
    }

    private fun handleStandEffect(effect: StandEffect) {
        when (effect) {
            is StandEffect.ZaWarudo -> startZaWarudo(effect.durationSeconds.toInt(), effect.invokedBy)
            is StandEffect.KingCrimson -> triggerKingCrimson(effect.erasedMessageIds)
            is StandEffect.Menacing -> triggerMenacing(effect.durationSeconds.toInt())
            is StandEffect.TimeTravel -> Unit
        }
    }

    private fun triggerLocalStandPreview(cmd: SlashCommand, invoker: String) {
        when (cmd) {
            is SlashCommand.ZaWarudo -> startZaWarudo(5, invoker)
            is SlashCommand.KingCrimson -> triggerKingCrimson(messages.takeLast(cmd.count.toInt()).map { it.id })
            is SlashCommand.Menacing -> triggerMenacing(6)
            else -> Unit
        }
    }

    private fun startZaWarudo(seconds: Int, invoker: String) {
        zaWarudoJob?.cancel()
        zaWarudoInvoker = invoker
        zaWarudoJob = viewModelScope.launch {
            for (sec in seconds downTo 1) {
                zaWarudoRemaining = sec
                delay(1000L)
            }
            zaWarudoRemaining = 0
        }
    }

    private fun triggerKingCrimson(erasedIds: List<String>) {
        messages = messages.filterNot { it.id in erasedIds }
        viewModelScope.launch {
            kingCrimsonFlash = true
            delay(900L)
            kingCrimsonFlash = false
        }
    }

    private fun triggerMenacing(seconds: Int) {
        viewModelScope.launch {
            menacingActive = true
            delay(seconds * 1000L)
            menacingActive = false
        }
    }

    override fun onCleared() {
        disconnectVoice()
        super.onCleared()
    }
}

private open class SdpObserverAdapter : SdpObserver {
    override fun onCreateSuccess(sdp: SessionDescription) {}
    override fun onSetSuccess() {}
    override fun onCreateFailure(error: String?) {}
    override fun onSetFailure(error: String?) {}
}
