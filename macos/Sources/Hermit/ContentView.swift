import SwiftUI
import UniformTypeIdentifiers
import AppKit

struct ContentView: View {
    @ObservedObject var viewModel: HermitViewModel

    @State private var showCreateRoom = false
    @State private var showJoinInvite = false
    @State private var showNewDM = false
    @State private var showSettings = false
    @State private var showCommandPalette = false
    @State private var replyQuote: String?

    var body: some View {
        ZStack {
            if viewModel.client == nil {
                OnboardingView(viewModel: viewModel)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                    .background(.ultraThickMaterial)
            } else {
                NavigationSplitView {
                    SidebarView(
                        viewModel: viewModel,
                        onCreateRoom: { showCreateRoom = true },
                        onJoinInvite: { showJoinInvite = true },
                        onNewDM: { showNewDM = true },
                        onOpenSettings: { showSettings = true }
                    )
                    .navigationSplitViewColumnWidth(min: 230, ideal: 264, max: 320)
                } detail: {
                    ChatWorkspaceView(viewModel: viewModel, replyQuote: $replyQuote)
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .background(HermitTheme.background)
                }
                .navigationSplitViewStyle(.balanced)
                .saturation(viewModel.standState.zaWarudoRemaining > 0 ? 0.0 : 1.0)
                .offset(x: viewModel.standState.shakePhase)
                .toolbar {
                    ToolbarItemGroup(placement: .automatic) {
                        Button {
                            showCommandPalette.toggle()
                        } label: {
                            Label("Quick Switcher (⌘K)", systemImage: "magnifyingglass")
                        }
                        .help("Quick Switcher (⌘K)")

                        if let roomId = viewModel.selectedChannel?.roomId,
                           let room = viewModel.rooms.first(where: { $0.roomId == roomId }) {
                            Button {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(room.inviteUri, forType: .string)
                                viewModel.statusBanner = "Copied hermit://join invite link"
                            } label: {
                                Label("Copy Invite", systemImage: "link.badge.plus")
                            }
                            .help("Copy hermit://join invite link")
                        }

                        if viewModel.isVoiceConnected {
                            Button {
                                viewModel.disconnectVoice()
                            } label: {
                                Label("Leave P2P Voice", systemImage: "phone.down.fill")
                                    .foregroundStyle(HermitTheme.crimson)
                            }
                            .help("Disconnect P2P Mesh Voice")
                        }

                        Button {
                            viewModel.openCreatorBugReportDM()
                        } label: {
                            Label("DM Creator (#0001)", systemImage: "ant")
                        }
                        .help("Report Bug / DM thenoobtheorist#0001")

                        Button {
                            showSettings = true
                        } label: {
                            Label("Settings", systemImage: "gearshape")
                        }
                        .help("Settings & .hermit Backup (⌘,)")
                    }
                }
            }

            StandEffectsOverlay(state: viewModel.standState)

            if showCommandPalette && viewModel.client != nil {
                CommandPaletteOverlay(
                    viewModel: viewModel,
                    isPresented: $showCommandPalette,
                    onCreateRoom: { showCreateRoom = true },
                    onJoinInvite: { showJoinInvite = true },
                    onNewDM: { showNewDM = true },
                    onOpenSettings: { showSettings = true }
                )
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .toggleCommandPalette)) { _ in
            if viewModel.client != nil {
                showCommandPalette.toggle()
            }
        }
        .onReceive(NotificationCenter.default.publisher(for: .openHermitSettings)) { _ in
            if viewModel.client != nil {
                showSettings = true
            }
        }
        .sheet(isPresented: $showCreateRoom) {
            CreateRoomSheet(viewModel: viewModel)
        }
        .sheet(isPresented: $showJoinInvite) {
            JoinInviteSheet(viewModel: viewModel)
        }
        .sheet(isPresented: $showNewDM) {
            StartDMSheet(viewModel: viewModel)
        }
        .sheet(isPresented: $showSettings) {
            SettingsSheet(viewModel: viewModel)
        }
    }
}

// MARK: - Onboarding
private struct OnboardingView: View {
    @ObservedObject var viewModel: HermitViewModel
    @State private var username: String = ""
    @State private var restorePassword: String = ""
    @State private var showRestoreImporter = false
    @State private var pendingBackupData: Data?
    @State private var errorMsg: String?

    var body: some View {
        VStack(spacing: 20) {
            CreatorHammerBlockIcon()
                .frame(width: 60, height: 60)

            Text("HERMIT")
                .font(HermitTheme.monoFont(size: 26, weight: .bold))
                .tracking(6)
                .foregroundStyle(HermitTheme.textPrimary)

            Text("macOS Native · Ed25519 Identity · ChaCha20-Poly1305 E2EE")
                .font(HermitTheme.monoFont(size: 12))
                .foregroundStyle(HermitTheme.textSecondary)

            VStack(spacing: 12) {
                TextField("Choose username (e.g. joseph)", text: $username)
                    .textFieldStyle(.plain)
                    .padding(12)
                    .background(.thinMaterial, in: RoundedRectangle(cornerRadius: 8))
                    .overlay(RoundedRectangle(cornerRadius: 8).stroke(HermitTheme.border, lineWidth: 1))
                    .font(HermitTheme.monoFont(size: 13))

                Button {
                    do {
                        try viewModel.openExistingOrCreate(username: username)
                    } catch {
                        errorMsg = error.localizedDescription
                    }
                } label: {
                    Text("Generate Ed25519 Identity")
                        .font(HermitTheme.uiFont(size: 13, weight: .semibold))
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 10)
                        .background(HermitTheme.purple)
                        .foregroundStyle(.white)
                        .clipShape(RoundedRectangle(cornerRadius: 8))
                }
                .buttonStyle(.plain)
                .disabled(username.trimmingCharacters(in: .whitespaces).count < 2)

                Divider().overlay(HermitTheme.border)

                Button {
                    showRestoreImporter = true
                } label: {
                    Text("Restore from .hermit Encrypted Backup")
                        .font(HermitTheme.uiFont(size: 12, weight: .medium))
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 9)
                        .background(.thinMaterial, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).stroke(HermitTheme.border, lineWidth: 1))
                        .foregroundStyle(HermitTheme.textPrimary)
                }
                .buttonStyle(.plain)

                if pendingBackupData != nil {
                    SecureField("Backup password", text: $restorePassword)
                        .textFieldStyle(.plain)
                        .padding(10)
                        .background(.thinMaterial, in: RoundedRectangle(cornerRadius: 8))
                        .overlay(RoundedRectangle(cornerRadius: 8).stroke(HermitTheme.border, lineWidth: 1))

                    Button("Decrypt & Restore") {
                        if let data = pendingBackupData {
                            viewModel.restoreBackup(data: data, password: restorePassword)
                        }
                    }
                    .buttonStyle(.borderedProminent)
                    .tint(HermitTheme.purple)
                }

                if let errorMsg {
                    Text(errorMsg)
                        .font(HermitTheme.monoFont(size: 11))
                        .foregroundStyle(HermitTheme.crimson)
                }
            }
            .frame(width: 380)
            .padding(24)
            .liquidGlassCard(cornerRadius: 16)
        }
        .fileImporter(isPresented: $showRestoreImporter, allowedContentTypes: [.data]) { result in
            if case .success(let url) = result, url.startAccessingSecurityScopedResource() {
                defer { url.stopAccessingSecurityScopedResource() }
                pendingBackupData = try? Data(contentsOf: url)
            }
        }
    }
}

// MARK: - Translucent Tahoe Sidebar
private struct SidebarView: View {
    @ObservedObject var viewModel: HermitViewModel
    let onCreateRoom: () -> Void
    let onJoinInvite: () -> Void
    let onNewDM: () -> Void
    let onOpenSettings: () -> Void

    var body: some View {
        VStack(spacing: 0) {
            VStack(alignment: .leading, spacing: 6) {
                HStack {
                    Text("HERMIT")
                        .font(HermitTheme.monoFont(size: 12, weight: .bold))
                        .tracking(2)
                        .foregroundStyle(HermitTheme.purple)
                    Spacer()
                    Circle()
                        .fill(viewModel.isConnected ? Color.green : HermitTheme.textSecondary)
                        .frame(width: 7, height: 7)
                }

                if let id = viewModel.identity {
                    HStack(spacing: 6) {
                        Text(id.handle)
                            .font(HermitTheme.monoFont(size: 12, weight: .semibold))
                            .foregroundStyle(HermitTheme.textPrimary)
                        if id.badge == .creator {
                            CreatorBadgePill()
                        }
                    }
                }
            }
            .padding(.horizontal, 14)
            .padding(.vertical, 12)

            HStack(spacing: 8) {
                SidebarActionButton(title: "New Room", systemImage: "plus", action: onCreateRoom)
                SidebarActionButton(title: "Join URI", systemImage: "link", action: onJoinInvite)
            }
            .padding(.horizontal, 12)
            .padding(.bottom, 8)

            List {
                ForEach(viewModel.rooms, id: \.roomId) { room in
                    Section {
                        ForEach(viewModel.channelsForRoom(room.roomId), id: \.channelId) { ch in
                            ChannelRow(
                                channel: ch,
                                isSelected: viewModel.selectedChannel?.channelId == ch.channelId,
                                isVoiceActive: viewModel.activeVoiceChannelId == ch.channelId,
                                onTap: {
                                    if ch.kind == .voice {
                                        viewModel.toggleVoiceChannel(ch)
                                    } else {
                                        viewModel.selectChannel(ch)
                                    }
                                }
                            )
                        }
                    } header: {
                        HStack {
                            Text(room.name.uppercased())
                                .font(HermitTheme.monoFont(size: 10, weight: .bold))
                                .foregroundStyle(HermitTheme.textSecondary)
                            Spacer()
                        }
                        .contextMenu {
                            Button("Copy hermit://join Invite Link") {
                                NSPasteboard.general.clearContents()
                                NSPasteboard.general.setString(room.inviteUri, forType: .string)
                                viewModel.statusBanner = "Copied hermit://join invite link"
                            }
                        }
                    }
                }

                Section {
                    ForEach(viewModel.dmChannels, id: \.channelId) { dm in
                        ChannelRow(
                            channel: dm,
                            isSelected: viewModel.selectedChannel?.channelId == dm.channelId,
                            isVoiceActive: false,
                            onTap: { viewModel.selectChannel(dm) }
                        )
                    }
                } header: {
                    HStack {
                        Text("DIRECT MESSAGES")
                            .font(HermitTheme.monoFont(size: 10, weight: .bold))
                            .foregroundStyle(HermitTheme.textSecondary)
                        Spacer()
                        Button(action: onNewDM) {
                            Image(systemName: "plus")
                                .font(.system(size: 10, weight: .bold))
                                .foregroundStyle(HermitTheme.textSecondary)
                        }
                        .buttonStyle(.plain)
                    }
                }
            }
            .listStyle(.sidebar)
            .scrollContentBackground(.hidden)

            VStack(spacing: 6) {
                Button {
                    viewModel.openCreatorBugReportDM()
                } label: {
                    HStack(spacing: 6) {
                        Image(systemName: "ant.fill")
                            .font(.system(size: 11))
                            .foregroundStyle(HermitTheme.purple)
                        Text("Report Bug / DM Creator")
                            .font(HermitTheme.uiFont(size: 12, weight: .medium))
                        Spacer()
                        Text("#0001")
                            .font(HermitTheme.monoFont(size: 10))
                            .foregroundStyle(HermitTheme.purple)
                    }
                    .padding(.horizontal, 10)
                    .padding(.vertical, 7)
                    .liquidGlassCard(cornerRadius: 8)
                }
                .buttonStyle(.plain)

                Button(action: onOpenSettings) {
                    HStack {
                        Image(systemName: "gearshape.fill")
                            .font(.system(size: 11))
                        Text("Settings & .hermit Backup")
                            .font(HermitTheme.uiFont(size: 12))
                        Spacer()
                        Text("⌘,")
                            .font(HermitTheme.monoFont(size: 10))
                    }
                    .foregroundStyle(HermitTheme.textSecondary)
                    .padding(.horizontal, 10)
                    .padding(.vertical, 5)
                }
                .buttonStyle(.plain)
            }
            .padding(10)
        }
        .background(.ultraThinMaterial)
    }
}

private struct SidebarActionButton: View {
    let title: String
    let systemImage: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 5) {
                Image(systemName: systemImage)
                    .font(.system(size: 11, weight: .semibold))
                Text(title)
                    .font(HermitTheme.uiFont(size: 11, weight: .semibold))
            }
            .frame(maxWidth: .infinity)
            .padding(.vertical, 6)
            .liquidGlassCard(cornerRadius: 7)
            .foregroundStyle(HermitTheme.textPrimary)
        }
        .buttonStyle(.plain)
    }
}

private struct ChannelRow: View {
    let channel: ChannelInfo
    let isSelected: Bool
    let isVoiceActive: Bool
    let onTap: () -> Void

    var body: some View {
        Button(action: onTap) {
            HStack(spacing: 7) {
                Image(systemName: iconName)
                    .font(.system(size: 12))
                    .foregroundStyle(isVoiceActive ? HermitTheme.purple : HermitTheme.textSecondary)
                Text(channel.name)
                    .font(HermitTheme.uiFont(size: 13, weight: isSelected ? .semibold : .regular))
                    .foregroundStyle(isSelected ? HermitTheme.textPrimary : HermitTheme.textSecondary)
                Spacer()
                if isVoiceActive {
                    Text("P2P")
                        .font(HermitTheme.monoFont(size: 9, weight: .bold))
                        .foregroundStyle(HermitTheme.purple)
                }
            }
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .background(
                RoundedRectangle(cornerRadius: 7, style: .continuous)
                    .fill(isSelected ? HermitTheme.purple.opacity(0.18) : Color.clear)
            )
        }
        .buttonStyle(.plain)
    }

    private var iconName: String {
        switch channel.kind {
        case .text: return "number"
        case .voice: return "speaker.wave.2.fill"
        case .dm: return "at"
        }
    }
}

// MARK: - Chat Workspace
private struct ChatWorkspaceView: View {
    @ObservedObject var viewModel: HermitViewModel
    @Binding var replyQuote: String?
    @State private var draft: String = ""

    var body: some View {
        VStack(spacing: 0) {
            HStack {
                if let ch = viewModel.selectedChannel {
                    Text(ch.kind == .text ? "# \(ch.name)" : ch.name)
                        .font(HermitTheme.uiFont(size: 14, weight: .semibold))
                        .foregroundStyle(HermitTheme.textPrimary)
                } else {
                    Text("Select a channel or press ⌘K")
                        .font(HermitTheme.uiFont(size: 14))
                        .foregroundStyle(HermitTheme.textSecondary)
                }
                Spacer()
                if !viewModel.voicePeers.isEmpty {
                    Text("Mesh Peers: \(viewModel.voicePeers.count)")
                        .font(HermitTheme.monoFont(size: 11))
                        .foregroundStyle(HermitTheme.purple)
                }
                Text(viewModel.connectionStatus)
                    .font(HermitTheme.monoFont(size: 11))
                    .foregroundStyle(HermitTheme.textSecondary)
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 10)
            .background(.ultraThinMaterial)

            Divider().overlay(HermitTheme.border)

            if let err = viewModel.errorBanner {
                HStack {
                    Text(err).font(HermitTheme.monoFont(size: 11)).foregroundStyle(HermitTheme.crimson)
                    Spacer()
                    Button("Dismiss") { viewModel.errorBanner = nil }.buttonStyle(.plain)
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 6)
                .background(HermitTheme.crimson.opacity(0.12))
            }

            if let info = viewModel.statusBanner {
                HStack {
                    Text(info).font(HermitTheme.monoFont(size: 11)).foregroundStyle(HermitTheme.purple)
                    Spacer()
                    Button("Dismiss") { viewModel.statusBanner = nil }.buttonStyle(.plain)
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 6)
                .background(HermitTheme.purple.opacity(0.12))
            }

            ScrollViewReader { proxy in
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 10) {
                        ForEach(viewModel.messages, id: \.id) { msg in
                            MessageBubble(msg: msg, onQuote: {
                                replyQuote = "> \(msg.senderHandle): \(msg.content)\n"
                                if !draft.hasPrefix("> ") {
                                    draft = "> \(msg.senderHandle): \(msg.content)\n" + draft
                                }
                            })
                            .id(msg.id)
                        }
                    }
                    .padding(18)
                }
                .onChange(of: viewModel.messages.count) { _, _ in
                    if let last = viewModel.messages.last {
                        withAnimation(.easeOut(duration: 0.2)) {
                            proxy.scrollTo(last.id, anchor: .bottom)
                        }
                    }
                }
            }

            VStack(spacing: 6) {
                if let quote = replyQuote {
                    HStack {
                        Text(quote.trimmingCharacters(in: .whitespacesAndNewlines))
                            .font(HermitTheme.monoFont(size: 11))
                            .foregroundStyle(HermitTheme.textSecondary)
                            .lineLimit(1)
                        Spacer()
                        Button {
                            replyQuote = nil
                        } label: {
                            Image(systemName: "xmark.circle.fill")
                                .foregroundStyle(HermitTheme.textSecondary)
                        }
                        .buttonStyle(.plain)
                    }
                    .padding(.horizontal, 12)
                }

                HStack(spacing: 10) {
                    TextField(
                        viewModel.standState.zaWarudoRemaining > 0
                            ? "TIME FROZEN (\(viewModel.standState.zaWarudoRemaining)s)..."
                            : "Message or /slash command (/poll, /za-warudo, /timetravel...)",
                        text: $draft
                    )
                    .textFieldStyle(.plain)
                    .disabled(viewModel.standState.zaWarudoRemaining > 0 || viewModel.selectedChannel == nil)
                    .font(HermitTheme.uiFont(size: 13))
                    .padding(.horizontal, 14)
                    .padding(.vertical, 10)
                    .liquidGlassCard(cornerRadius: 12)
                    .onSubmit(submit)

                    Button(action: submit) {
                        Image(systemName: "arrow.up.circle.fill")
                            .font(.system(size: 26))
                            .foregroundStyle(HermitTheme.purple)
                    }
                    .buttonStyle(.plain)
                    .disabled(draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || viewModel.standState.zaWarudoRemaining > 0)
                }
            }
            .padding(14)
        }
    }

    private func submit() {
        let text = draft.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        draft = ""
        replyQuote = nil
        viewModel.sendMessage(text)
    }
}

private struct MessageBubble: View {
    let msg: ChatMessage
    let onQuote: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            HStack(spacing: 8) {
                Text(msg.senderHandle)
                    .font(HermitTheme.monoFont(size: 12, weight: .semibold))
                    .foregroundStyle(msg.senderBadge == .creator ? HermitTheme.purple : HermitTheme.textPrimary)

                if msg.senderBadge == .creator {
                    CreatorBadgePill()
                } else if msg.senderBadge == .owner {
                    RolePill(text: "OWNER")
                } else if msg.senderBadge == .moderator {
                    RolePill(text: "MOD")
                }

                if let era = msg.eraBadge {
                    Text(era)
                        .font(HermitTheme.monoFont(size: 10, weight: .bold))
                        .foregroundStyle(HermitTheme.amber)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .background(HermitTheme.amber.opacity(0.15))
                        .clipShape(Capsule())
                }

                Spacer()

                Text(formattedTimestamp)
                    .font(HermitTheme.monoFont(size: 10))
                    .foregroundStyle(HermitTheme.textSecondary)
            }

            Text(msg.content)
                .font(HermitTheme.uiFont(size: 13.5))
                .foregroundStyle(HermitTheme.textPrimary)
                .textSelection(.enabled)
        }
        .padding(12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .liquidGlassCard(cornerRadius: 12, highlighted: msg.senderBadge == .creator)
        // Native macOS NSMenu right-click context menu
        .contextMenu {
            Button("Reply / Quote") {
                onQuote()
            }
            Button("Copy Message Text") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(msg.content, forType: .string)
            }
            Button("Copy Sender Handle (\(msg.senderHandle))") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(msg.senderHandle, forType: .string)
            }
            Divider()
            Button("Copy Message ID") {
                NSPasteboard.general.clearContents()
                NSPasteboard.general.setString(msg.id, forType: .string)
            }
        }
    }

    private var formattedTimestamp: String {
        if let custom = msg.displayTimestamp {
            return custom
        }
        let date = Date(timeIntervalSince1970: TimeInterval(msg.createdAtMs) / 1000.0)
        let fmt = DateFormatter()
        fmt.dateFormat = "HH:mm:ss"
        return fmt.string(from: date)
    }
}

private struct RolePill: View {
    let text: String
    var body: some View {
        Text(text)
            .font(HermitTheme.monoFont(size: 9, weight: .bold))
            .foregroundStyle(HermitTheme.textSecondary)
            .padding(.horizontal, 6)
            .padding(.vertical, 2)
            .background(Color.white.opacity(0.06))
            .overlay(Capsule().stroke(HermitTheme.border, lineWidth: 1))
    }
}

// MARK: - Sheets
private struct CreateRoomSheet: View {
    @ObservedObject var viewModel: HermitViewModel
    @Environment(\.dismiss) private var dismiss
    @State private var name = ""
    @State private var createdUri: String?

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Create Encrypted Room").font(.headline)
            TextField("Room name", text: $name)
                .textFieldStyle(.roundedBorder)
            if let uri = createdUri {
                Text("Invite Link (zero-leak E2EE key embedded):")
                    .font(HermitTheme.monoFont(size: 11))
                    .foregroundStyle(HermitTheme.textSecondary)
                Text(uri)
                    .font(HermitTheme.monoFont(size: 11))
                    .textSelection(.enabled)
                    .padding(8)
                    .liquidGlassCard(cornerRadius: 8)
            }
            HStack {
                Spacer()
                Button("Close") { dismiss() }
                Button("Create") {
                    createdUri = viewModel.createRoom(name: name)
                }
                .buttonStyle(.borderedProminent)
                .tint(HermitTheme.purple)
                .disabled(name.trimmingCharacters(in: .whitespaces).isEmpty)
            }
        }
        .padding(20)
        .frame(width: 440)
    }
}

private struct JoinInviteSheet: View {
    @ObservedObject var viewModel: HermitViewModel
    @Environment(\.dismiss) private var dismiss
    @State private var uri = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Join via hermit://join Invite").font(.headline)
            TextField("hermit://join?room=...&key=...", text: $uri)
                .textFieldStyle(.roundedBorder)
                .font(HermitTheme.monoFont(size: 11))
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }
                Button("Join") {
                    viewModel.joinInvite(uri: uri)
                    dismiss()
                }
                .buttonStyle(.borderedProminent)
                .tint(HermitTheme.purple)
            }
        }
        .padding(20)
        .frame(width: 440)
    }
}

private struct StartDMSheet: View {
    @ObservedObject var viewModel: HermitViewModel
    @Environment(\.dismiss) private var dismiss
    @State private var handle = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Start 1-on-1 DM").font(.headline)
            TextField("username#tag (e.g. thenoobtheorist#0001)", text: $handle)
                .textFieldStyle(.roundedBorder)
                .font(HermitTheme.monoFont(size: 12))
            HStack {
                Spacer()
                Button("Cancel") { dismiss() }
                Button("Open DM") {
                    viewModel.startDM(handle: handle)
                    dismiss()
                }
                .buttonStyle(.borderedProminent)
                .tint(HermitTheme.purple)
            }
        }
        .padding(20)
        .frame(width: 400)
    }
}

private struct SettingsSheet: View {
    @ObservedObject var viewModel: HermitViewModel
    @Environment(\.dismiss) private var dismiss
    @State private var backupPassword = ""
    @State private var showExporter = false
    @State private var exportedDoc: HermitBackupDocument?
    @State private var customStunText = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 16) {
            Text("Hermit Settings").font(.headline)

            GroupBox("Custom Server Override (Supabase + P2P WebRTC STUN)") {
                VStack(spacing: 8) {
                    TextField("Supabase URL", text: $viewModel.backendConfig.supabaseUrl)
                        .textFieldStyle(.roundedBorder)
                    TextField("Supabase Anon Key", text: $viewModel.backendConfig.supabaseAnonKey)
                        .textFieldStyle(.roundedBorder)
                    TextField("Custom STUN Servers (comma-separated; blank = Google free STUN)", text: $customStunText)
                        .textFieldStyle(.roundedBorder)
                    HStack {
                        Spacer()
                        Button("Save Server Config") {
                            viewModel.backendConfig.customStunServers = customStunText
                                .split(separator: ",")
                                .map { $0.trimmingCharacters(in: .whitespacesAndNewlines) }
                                .filter { !$0.isEmpty }
                            viewModel.saveBackendConfig()
                        }
                        .buttonStyle(.borderedProminent)
                        .tint(HermitTheme.purple)
                    }
                }
                .padding(6)
            }
            .onAppear {
                customStunText = viewModel.backendConfig.customStunServers.joined(separator: ", ")
            }

            GroupBox("Local SQLite History Retention") {
                HStack {
                    Picker("Retention", selection: Binding(
                        get: { viewModel.retentionPolicy },
                        set: { viewModel.updateRetention($0) }
                    )) {
                        Text("Forever").tag(RetentionPolicy.forever)
                        Text("30 Days").tag(RetentionPolicy.days30)
                        Text("Off").tag(RetentionPolicy.off)
                    }
                    .pickerStyle(.segmented)

                    Button("Wipe History") {
                        viewModel.wipeLocalHistory()
                    }
                    .foregroundStyle(HermitTheme.crimson)
                }
                .padding(6)
            }

            GroupBox("Export .hermit Encrypted Backup (Argon2id + ChaCha20-Poly1305)") {
                HStack {
                    SecureField("Archive password", text: $backupPassword)
                        .textFieldStyle(.roundedBorder)
                    Button("Export .hermit") {
                        if let data = viewModel.exportBackupData(password: backupPassword) {
                            exportedDoc = HermitBackupDocument(data: data)
                            showExporter = true
                        }
                    }
                    .disabled(backupPassword.isEmpty)
                }
                .padding(6)
            }

            HStack {
                Spacer()
                Button("Done") { dismiss() }
            }
        }
        .padding(20)
        .frame(width: 540)
        .fileExporter(
            isPresented: $showExporter,
            document: exportedDoc,
            contentType: .data,
            defaultFilename: "identity.hermit"
        ) { _ in }
    }
}

private struct HermitBackupDocument: FileDocument {
    static var readableContentTypes: [UTType] { [.data] }
    var data: Data

    init(data: Data) {
        self.data = data
    }

    init(configuration: ReadConfiguration) throws {
        self.data = configuration.file.regularFileContents ?? Data()
    }

    func fileWrapper(configuration: WriteConfiguration) throws -> FileWrapper {
        FileWrapper(regularFileWithContents: data)
    }
}
