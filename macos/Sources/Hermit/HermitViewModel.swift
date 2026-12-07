import Foundation
import SwiftUI
import Combine
#if canImport(WebRTC)
@preconcurrency import WebRTC
#endif

@MainActor
final class HermitViewModel: ObservableObject {
    @Published var client: HermitClient?
    @Published var identity: DeviceIdentity?
    @Published var rooms: [SavedRoom] = []
    @Published var channels: [ChannelInfo] = []
    @Published var dmChannels: [ChannelInfo] = []
    @Published var selectedChannel: ChannelInfo?
    @Published var messages: [ChatMessage] = []

    @Published var backendConfig: BackendConfig = defaultBackendConfig()
    @Published var retentionPolicy: RetentionPolicy = .forever
    @Published var connectionStatus: String = "Offline"
    @Published var isConnected: Bool = false
    @Published var statusBanner: String?
    @Published var errorBanner: String?

    @Published var standState = StandOverlayState()
    @Published var activeVoiceChannelId: String?
    @Published var isVoiceConnected: Bool = false
    @Published var voicePeers: [String] = []

    #if canImport(WebRTC)
    private lazy var rtcFactory: RTCPeerConnectionFactory = {
        RTCInitializeSSL()
        return RTCPeerConnectionFactory()
    }()
    private var peerConnections: [String: RTCPeerConnection] = [:]
    private var localAudioTrack: RTCAudioTrack?
    private var peerDelegates: [String: MeshPeerDelegate] = [:]
    #endif
    private var activeMeshConfig: P2pMeshConfig?

    private let dbPath: String
    private var zaWarudoTimer: Timer?

    init() {
        let appSupport = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first!
        let hermitDir = appSupport.appendingPathComponent("com.thenoobtheorist.hermit", isDirectory: true)
        try? FileManager.default.createDirectory(at: hermitDir, withIntermediateDirectories: true)
        self.dbPath = hermitDir.appendingPathComponent("hermit.db").path

        if FileManager.default.fileExists(atPath: dbPath) {
            try? openExistingOrCreate(username: "hermituser")
        }
    }

    func openExistingOrCreate(username: String) throws {
        let c = try HermitClient(dbPath: dbPath, username: username, config: nil)
        bindClient(c)
    }

    func restoreBackup(data: Data, password: String) {
        do {
            let c = try HermitClient.restoreFromBackup(
                dbPath: dbPath,
                backupBytes: data,
                password: password,
                config: nil
            )
            bindClient(c)
            statusBanner = "Restored .hermit backup for \(c.getIdentity().handle)"
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    private func bindClient(_ c: HermitClient) {
        self.client = c
        self.identity = c.getIdentity()
        self.backendConfig = c.getBackendConfig()
        self.retentionPolicy = (try? c.getRetentionPolicy()) ?? .forever
        refreshWorkspace()
        try? _ = c.registerProfile()
    }

    func refreshWorkspace() {
        guard let client else { return }
        rooms = (try? client.listSavedRooms()) ?? []
        let all = (try? client.listAllChannels()) ?? []
        dmChannels = all.filter { $0.kind == .dm }
        if let selected = selectedChannel {
            channels = all.filter { $0.kind != .dm }
            loadMessages(for: selected.channelId)
        } else {
            channels = all.filter { $0.kind != .dm }
            if let first = channels.first ?? dmChannels.first {
                selectChannel(first)
            }
        }
    }

    func channelsForRoom(_ roomId: String) -> [ChannelInfo] {
        channels.filter { $0.roomId == roomId }
    }

    func selectChannel(_ ch: ChannelInfo) {
        selectedChannel = ch
        loadMessages(for: ch.channelId)
        connectRealtime(channelId: ch.channelId)
    }

    private func loadMessages(for channelId: String) {
        guard let client else { return }
        messages = (try? client.loadHistory(channelId: channelId, limit: 200)) ?? []
    }

    private func connectRealtime(channelId: String) {
        guard let client else { return }
        let listener = SwiftMessageListener(owner: self, channelId: channelId)
        do {
            try client.connectRealtime(channelId: channelId, listener: listener)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func sendMessage(_ text: String) {
        guard let client, let ch = selectedChannel else { return }
        guard standState.zaWarudoRemaining == 0 else {
            errorBanner = "Chat frozen by ZA WARUDO!"
            return
        }
        do {
            let msg = try client.sendMessage(channelId: ch.channelId, text: text)
            if !messages.contains(where: { $0.id == msg.id }) {
                messages.append(msg)
            }
            if let cmd = try parseSlashCommand(input: text) {
                triggerLocalStandPreview(cmd: cmd, channelId: ch.channelId, handle: msg.senderHandle)
            }
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func createRoom(name: String) -> String? {
        guard let client else { return nil }
        do {
            let created = try client.createRoom(name: name)
            refreshWorkspace()
            if let first = created.channels.first {
                selectChannel(first)
            }
            statusBanner = "Created room '\(created.room.name)'"
            return created.inviteLink.uri
        } catch {
            errorBanner = error.localizedDescription
            return nil
        }
    }

    func handleIncomingURL(_ url: URL) {
        guard url.scheme?.lowercased() == "hermit" else { return }
        joinInvite(uri: url.absoluteString)
    }

    func joinInvite(uri: String) {
        guard let client else { return }
        do {
            let room = try client.joinRoomByInvite(inviteUri: uri)
            refreshWorkspace()
            if let ch = channelsForRoom(room.roomId).first {
                selectChannel(ch)
            }
            statusBanner = "Joined E2EE room '\(room.name)'"
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func startDM(handle: String) {
        guard let client else { return }
        do {
            let ch = try client.startDm(targetHandle: handle)
            refreshWorkspace()
            selectChannel(ch)
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func openCreatorBugReportDM() {
        guard let client else { return }
        do {
            let ch = try client.openCreatorBugReportDm()
            refreshWorkspace()
            selectChannel(ch)
            statusBanner = "Opened direct encrypted channel to thenoobtheorist#0001"
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func saveBackendConfig() {
        guard let client else { return }
        do {
            try client.updateBackendConfig(config: backendConfig)
            try _ = client.registerProfile()
            statusBanner = "Updated Supabase & P2P STUN configuration"
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func updateRetention(_ policy: RetentionPolicy) {
        guard let client else { return }
        do {
            try client.setRetentionPolicy(policy: policy)
            retentionPolicy = policy
            if let ch = selectedChannel {
                loadMessages(for: ch.channelId)
            }
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func wipeLocalHistory() {
        guard let client else { return }
        do {
            try client.wipeLocalHistory()
            messages = []
            statusBanner = "Local SQLite history wiped"
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func exportBackupData(password: String) -> Data? {
        guard let client else { return nil }
        do {
            return try client.exportHermitBackup(password: password)
        } catch {
            errorBanner = error.localizedDescription
            return nil
        }
    }

    // MARK: - Unlimited P2P Mesh WebRTC (Signaled over Supabase Realtime + Google Free STUN)
    func toggleVoiceChannel(_ channel: ChannelInfo) {
        if activeVoiceChannelId == channel.channelId {
            disconnectVoice()
            return
        }
        disconnectVoice()
        guard let client else { return }
        let meshCfg = client.getP2pMeshConfig(channelId: channel.channelId)
        activeMeshConfig = meshCfg

        #if canImport(WebRTC)
        let audioSource = rtcFactory.audioSource(with: RTCMediaConstraints(mandatoryConstraints: nil, optionalConstraints: nil))
        localAudioTrack = rtcFactory.audioTrack(with: audioSource, trackId: "hermit_audio_\(meshCfg.localPubkey.prefix(8))")
        #endif

        let listener = SwiftWebRtcSignalListener(owner: self)
        do {
            try client.connectWebrtcSignaling(channelId: channel.channelId, listener: listener)
            activeVoiceChannelId = channel.channelId
            isVoiceConnected = true
            statusBanner = "Joined P2P Mesh voice #\(channel.name) (Google STUN)"
        } catch {
            errorBanner = error.localizedDescription
        }
    }

    func disconnectVoice() {
        if let chId = activeVoiceChannelId, let client {
            try? client.sendWebrtcSignal(
                channelId: chId,
                toPubkey: nil,
                kind: .leave,
                sdp: nil,
                candidate: nil,
                sdpMid: nil,
                sdpMLineIndex: nil
            )
            client.disconnectWebrtcSignaling()
        }
        #if canImport(WebRTC)
        for (_, pc) in peerConnections {
            pc.close()
        }
        peerConnections.removeAll()
        peerDelegates.removeAll()
        localAudioTrack = nil
        #endif
        activeMeshConfig = nil
        voicePeers.removeAll()
        activeVoiceChannelId = nil
        isVoiceConnected = false
    }

    func handleWebRtcSignal(_ signal: WebRtcSignal) {
        guard let meshCfg = activeMeshConfig, signal.channelId == meshCfg.channelId else { return }
        switch signal.kind {
        case .join:
            if !voicePeers.contains(signal.fromHandle) {
                voicePeers.append(signal.fromHandle)
            }
            #if canImport(WebRTC)
            let pc = ensurePeerConnection(peerPubkey: signal.fromPubkey, meshCfg: meshCfg)
            if meshCfg.localPubkey < signal.fromPubkey {
                let channelId = meshCfg.channelId
                let toPubkey = signal.fromPubkey
                pc.offer(for: RTCMediaConstraints(mandatoryConstraints: ["OfferToReceiveAudio": "true"], optionalConstraints: nil)) { [weak self] sdp, _ in
                    guard let sdp else { return }
                    let sdpText = sdp.sdp
                    pc.setLocalDescription(sdp) { _ in }
                    let owner = self
                    Task { @MainActor in
                        try? owner?.client?.sendWebrtcSignal(
                            channelId: channelId,
                            toPubkey: toPubkey,
                            kind: .offer,
                            sdp: sdpText,
                            candidate: nil,
                            sdpMid: nil,
                            sdpMLineIndex: nil
                        )
                    }
                }
            }
            #endif
        case .leave:
            voicePeers.removeAll { $0 == signal.fromHandle }
            #if canImport(WebRTC)
            peerConnections[signal.fromPubkey]?.close()
            peerConnections.removeValue(forKey: signal.fromPubkey)
            peerDelegates.removeValue(forKey: signal.fromPubkey)
            #endif
        case .offer:
            #if canImport(WebRTC)
            guard let sdpStr = signal.sdp else { return }
            let pc = ensurePeerConnection(peerPubkey: signal.fromPubkey, meshCfg: meshCfg)
            let remote = RTCSessionDescription(type: .offer, sdp: sdpStr)
            let channelId = meshCfg.channelId
            let toPubkey = signal.fromPubkey
            pc.setRemoteDescription(remote) { [weak self] _ in
                pc.answer(for: RTCMediaConstraints(mandatoryConstraints: ["OfferToReceiveAudio": "true"], optionalConstraints: nil)) { answerSdp, _ in
                    guard let answerSdp else { return }
                    let answerText = answerSdp.sdp
                    pc.setLocalDescription(answerSdp) { _ in }
                    let owner = self
                    Task { @MainActor in
                        try? owner?.client?.sendWebrtcSignal(
                            channelId: channelId,
                            toPubkey: toPubkey,
                            kind: .answer,
                            sdp: answerText,
                            candidate: nil,
                            sdpMid: nil,
                            sdpMLineIndex: nil
                        )
                    }
                }
            }
            #endif
        case .answer:
            #if canImport(WebRTC)
            guard let sdpStr = signal.sdp, let pc = peerConnections[signal.fromPubkey] else { return }
            pc.setRemoteDescription(RTCSessionDescription(type: .answer, sdp: sdpStr)) { _ in }
            #endif
        case .iceCandidate:
            #if canImport(WebRTC)
            guard let candStr = signal.candidate,
                  let idx = signal.sdpMLineIndex,
                  let pc = peerConnections[signal.fromPubkey] else { return }
            let cand = RTCIceCandidate(sdp: candStr, sdpMLineIndex: idx, sdpMid: signal.sdpMid)
            pc.add(cand) { _ in }
            #endif
        }
    }

    #if canImport(WebRTC)
    private func ensurePeerConnection(peerPubkey: String, meshCfg: P2pMeshConfig) -> RTCPeerConnection {
        if let existing = peerConnections[peerPubkey] {
            return existing
        }
        let config = RTCConfiguration()
        config.iceServers = meshCfg.iceServers.map { RTCIceServer(urlStrings: $0.urls) }
        config.sdpSemantics = .unifiedPlan
        let delegate = MeshPeerDelegate(owner: self, channelId: meshCfg.channelId, peerPubkey: peerPubkey)
        let pc = rtcFactory.peerConnection(with: config, constraints: RTCMediaConstraints(mandatoryConstraints: nil, optionalConstraints: nil), delegate: delegate)!
        if let localAudioTrack {
            pc.add(localAudioTrack, streamIds: ["hermit_mesh"])
        }
        peerDelegates[peerPubkey] = delegate
        peerConnections[peerPubkey] = pc
        return pc
    }
    #endif

    // MARK: - Stand Effect Handlers
    func handleStandEffect(_ effect: StandEffect) {
        switch effect {
        case .zaWarudo(let durationSeconds, _, let invokedBy):
            startZaWarudo(seconds: Int(durationSeconds), invoker: invokedBy)
        case .kingCrimson(_, let erasedIds, _):
            triggerKingCrimson(erasedIds: erasedIds)
        case .menacing(_, let durationSeconds):
            triggerMenacing(seconds: Int(durationSeconds))
        case .timeTravel:
            break
        }
    }

    private func triggerLocalStandPreview(cmd: SlashCommand, channelId: String, handle: String) {
        switch cmd {
        case .zaWarudo:
            startZaWarudo(seconds: 5, invoker: handle)
        case .kingCrimson(let count):
            let ids = messages.suffix(Int(count)).map(\.id)
            triggerKingCrimson(erasedIds: Array(ids))
        case .menacing:
            triggerMenacing(seconds: 6)
        default:
            break
        }
    }

    private func startZaWarudo(seconds: Int, invoker: String) {
        zaWarudoTimer?.invalidate()
        standState.zaWarudoInvoker = invoker
        standState.zaWarudoRemaining = max(1, seconds)
        zaWarudoTimer = Timer.scheduledTimer(withTimeInterval: 1.0, repeats: true) { [weak self] timer in
            Task { @MainActor in
                guard let self else {
                    timer.invalidate()
                    return
                }
                if self.standState.zaWarudoRemaining > 1 {
                    self.standState.zaWarudoRemaining -= 1
                } else {
                    self.standState.zaWarudoRemaining = 0
                    timer.invalidate()
                }
            }
        }
    }

    private func triggerKingCrimson(erasedIds: [String]) {
        withAnimation(.easeInOut(duration: 0.15)) {
            standState.kingCrimsonFlash = true
        }
        messages.removeAll { erasedIds.contains($0.id) }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.9) {
            withAnimation(.easeOut(duration: 0.25)) {
                self.standState.kingCrimsonFlash = false
            }
        }
    }

    private func triggerMenacing(seconds: Int) {
        withAnimation(.easeIn(duration: 0.2)) {
            standState.menacingActive = true
        }
        withAnimation(.linear(duration: 0.08).repeatCount(14, autoreverses: true)) {
            standState.shakePhase = 8
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + .seconds(seconds)) {
            withAnimation(.easeOut(duration: 0.3)) {
                self.standState.menacingActive = false
                self.standState.shakePhase = 0
            }
        }
    }
}

private final class SwiftMessageListener: MessageListener {
    weak var owner: HermitViewModel?
    let channelId: String

    init(owner: HermitViewModel, channelId: String) {
        self.owner = owner
        self.channelId = channelId
    }

    func onMessage(message: ChatMessage) {
        Task { @MainActor in
            guard let owner, owner.selectedChannel?.channelId == message.channelId else { return }
            if !owner.messages.contains(where: { $0.id == message.id }) {
                owner.messages.append(message)
            }
        }
    }

    func onStandEffect(effect: StandEffect) {
        Task { @MainActor in
            owner?.handleStandEffect(effect)
        }
    }

    func onConnectionState(connected: Bool, status: String) {
        Task { @MainActor in
            owner?.isConnected = connected
            owner?.connectionStatus = status
        }
    }

    func onError(message: String) {
        Task { @MainActor in
            owner?.errorBanner = message
        }
    }
}

private final class SwiftWebRtcSignalListener: WebRtcSignalListener {
    weak var owner: HermitViewModel?

    init(owner: HermitViewModel) {
        self.owner = owner
    }

    func onSignal(signal: WebRtcSignal) {
        Task { @MainActor in
            owner?.handleWebRtcSignal(signal)
        }
    }

    func onSignalingState(connected: Bool, status: String) {
        Task { @MainActor in
            owner?.statusBanner = status
            if !connected {
                owner?.isVoiceConnected = false
            }
        }
    }

    func onError(message: String) {
        Task { @MainActor in
            owner?.errorBanner = message
        }
    }
}

#if canImport(WebRTC)
private final class MeshPeerDelegate: NSObject, RTCPeerConnectionDelegate {
    weak var owner: HermitViewModel?
    let channelId: String
    let peerPubkey: String

    init(owner: HermitViewModel, channelId: String, peerPubkey: String) {
        self.owner = owner
        self.channelId = channelId
        self.peerPubkey = peerPubkey
    }

    func peerConnection(_ peerConnection: RTCPeerConnection, didChange stateChanged: RTCSignalingState) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didAdd stream: RTCMediaStream) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didRemove stream: RTCMediaStream) {}
    func peerConnectionShouldNegotiate(_ peerConnection: RTCPeerConnection) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didChange newState: RTCIceConnectionState) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didChange newState: RTCIceGatheringState) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didRemove candidates: [RTCIceCandidate]) {}
    func peerConnection(_ peerConnection: RTCPeerConnection, didOpen dataChannel: RTCDataChannel) {}

    func peerConnection(_ peerConnection: RTCPeerConnection, didGenerate candidate: RTCIceCandidate) {
        Task { @MainActor in
            try? owner?.client?.sendWebrtcSignal(
                channelId: channelId,
                toPubkey: peerPubkey,
                kind: .iceCandidate,
                sdp: nil,
                candidate: candidate.sdp,
                sdpMid: candidate.sdpMid,
                sdpMLineIndex: candidate.sdpMLineIndex
            )
        }
    }
}
#endif
