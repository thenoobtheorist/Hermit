import SwiftUI

struct CommandPaletteItem: Identifiable {
    let id: String
    let title: String
    let subtitle: String
    let icon: String
    let shortcutHint: String?
    let action: () -> Void
}

/// Native macOS Spotlight-style Cmd+K Quick Switcher palette over translucent Liquid Glass material.
struct CommandPaletteOverlay: View {
    @ObservedObject var viewModel: HermitViewModel
    @Binding var isPresented: Bool
    let onCreateRoom: () -> Void
    let onJoinInvite: () -> Void
    let onNewDM: () -> Void
    let onOpenSettings: () -> Void

    @State private var query: String = ""
    @FocusState private var searchFocused: Bool

    var body: some View {
        ZStack {
            Color.black.opacity(0.45)
                .ignoresSafeArea()
                .onTapGesture { isPresented = false }

            VStack(spacing: 0) {
                HStack(spacing: 10) {
                    Image(systemName: "magnifyingglass")
                        .font(.system(size: 16, weight: .medium))
                        .foregroundStyle(HermitTheme.purple)

                    TextField("Jump to channel, DM, or command...", text: $query)
                        .textFieldStyle(.plain)
                        .font(HermitTheme.uiFont(size: 16))
                        .focused($searchFocused)
                        .onSubmit {
                            if let first = filteredItems.first {
                                first.action()
                                isPresented = false
                            }
                        }

                    Text("ESC")
                        .font(HermitTheme.monoFont(size: 10, weight: .semibold))
                        .foregroundStyle(HermitTheme.textSecondary)
                        .padding(.horizontal, 6)
                        .padding(.vertical, 3)
                        .background(Color.white.opacity(0.06), in: RoundedRectangle(cornerRadius: 5))
                }
                .padding(.horizontal, 16)
                .padding(.vertical, 14)

                Divider().overlay(HermitTheme.border)

                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 2) {
                        ForEach(filteredItems) { item in
                            Button {
                                item.action()
                                isPresented = false
                            } label: {
                                HStack(spacing: 10) {
                                    Image(systemName: item.icon)
                                        .font(.system(size: 13))
                                        .foregroundStyle(HermitTheme.purple)
                                        .frame(width: 20)

                                    VStack(alignment: .leading, spacing: 1) {
                                        Text(item.title)
                                            .font(HermitTheme.uiFont(size: 13, weight: .medium))
                                            .foregroundStyle(HermitTheme.textPrimary)
                                        Text(item.subtitle)
                                            .font(HermitTheme.monoFont(size: 10))
                                            .foregroundStyle(HermitTheme.textSecondary)
                                    }
                                    Spacer()
                                    if let hint = item.shortcutHint {
                                        Text(hint)
                                            .font(HermitTheme.monoFont(size: 10))
                                            .foregroundStyle(HermitTheme.textSecondary)
                                    }
                                }
                                .padding(.horizontal, 14)
                                .padding(.vertical, 8)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(6)
                }
                .frame(maxHeight: 320)
            }
            .frame(width: 540)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: 16, style: .continuous)
                    .strokeBorder(HermitTheme.glassHighlight, lineWidth: 1)
            )
            .shadow(color: .black.opacity(0.55), radius: 32, y: 12)
            .padding(.top, 80)
            .frame(maxHeight: .infinity, alignment: .top)
        }
        .onAppear {
            searchFocused = true
        }
        .onExitCommand {
            isPresented = false
        }
    }

    private var allItems: [CommandPaletteItem] {
        var items: [CommandPaletteItem] = []

        for ch in viewModel.channels {
            let roomName = viewModel.rooms.first(where: { $0.roomId == ch.roomId })?.name ?? "Room"
            items.append(CommandPaletteItem(
                id: "ch-\(ch.channelId)",
                title: ch.kind == .voice ? "Join Voice · \(ch.name)" : "# \(ch.name)",
                subtitle: roomName,
                icon: ch.kind == .voice ? "speaker.wave.2.fill" : "number",
                shortcutHint: ch.kind == .voice ? "P2P" : nil,
                action: {
                    if ch.kind == .voice { viewModel.toggleVoiceChannel(ch) }
                    else { viewModel.selectChannel(ch) }
                }
            ))
        }

        for dm in viewModel.dmChannels {
            items.append(CommandPaletteItem(
                id: "dm-\(dm.channelId)",
                title: dm.name,
                subtitle: "Encrypted 1-on-1 DM",
                icon: "at",
                shortcutHint: nil,
                action: { viewModel.selectChannel(dm) }
            ))
        }

        items.append(contentsOf: [
            CommandPaletteItem(
                id: "act-new-room",
                title: "New Encrypted Room",
                subtitle: "Create E2EE workspace + hermit://join invite",
                icon: "plus.square.fill",
                shortcutHint: "Action",
                action: onCreateRoom
            ),
            CommandPaletteItem(
                id: "act-join",
                title: "Join via hermit://join Invite",
                subtitle: "Paste room invite URI",
                icon: "link",
                shortcutHint: "Action",
                action: onJoinInvite
            ),
            CommandPaletteItem(
                id: "act-dm",
                title: "Start Direct Message",
                subtitle: "Lookup user by username#tag",
                icon: "person.badge.plus",
                shortcutHint: "Action",
                action: onNewDM
            ),
            CommandPaletteItem(
                id: "act-bug",
                title: "Report Bug / DM Creator",
                subtitle: "Open encrypted DM with thenoobtheorist#0001",
                icon: "ant.fill",
                shortcutHint: "#0001",
                action: { viewModel.openCreatorBugReportDM() }
            ),
            CommandPaletteItem(
                id: "act-settings",
                title: "Settings & .hermit Backup",
                subtitle: "Custom Supabase / STUN server, retention, Argon2id backup",
                icon: "gearshape.fill",
                shortcutHint: "⌘,",
                action: onOpenSettings
            )
        ])

        return items
    }

    private var filteredItems: [CommandPaletteItem] {
        let q = query.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if q.isEmpty { return allItems }
        return allItems.filter {
            $0.title.lowercased().contains(q) || $0.subtitle.lowercased().contains(q)
        }
    }
}
