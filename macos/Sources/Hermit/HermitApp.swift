import SwiftUI
import AppKit

extension Notification.Name {
    static let toggleCommandPalette = Notification.Name("hermit.toggleCommandPalette")
    static let openHermitSettings = Notification.Name("hermit.openSettings")
}

@main
struct HermitApp: App {
    @StateObject private var viewModel = HermitViewModel()

    init() {
        if let url = Bundle.module.url(forResource: "hermit_icon", withExtension: "png"),
           let image = NSImage(contentsOf: url) {
            NSApplication.shared.applicationIconImage = image
        }
    }

    var body: some Scene {
        WindowGroup {
            ContentView(viewModel: viewModel)
                .frame(minWidth: 960, minHeight: 640)
                .preferredColorScheme(.dark)
                .onOpenURL { url in
                    viewModel.handleIncomingURL(url)
                }
        }
        .windowStyle(.titleBar)
        .windowToolbarStyle(.unified(showsTitle: true))
        .commands {
            CommandGroup(replacing: .newItem) {}
            CommandGroup(after: .toolbar) {
                Button("Quick Switcher") {
                    NotificationCenter.default.post(name: .toggleCommandPalette, object: nil)
                }
                .keyboardShortcut("k", modifiers: .command)

                Button("Settings & .hermit Backup") {
                    NotificationCenter.default.post(name: .openHermitSettings, object: nil)
                }
                .keyboardShortcut(",", modifiers: .command)
            }
        }
    }
}
