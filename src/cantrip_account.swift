import AppKit
import SwiftUI
import os

public typealias VaultPost = @convention(c) @Sendable (
    UnsafePointer<CChar>, UnsafeRawPointer, Int, UnsafeMutableRawPointer, Int
) -> Int
public typealias VaultKey = @convention(c) @Sendable (Int32, UnsafeMutableRawPointer, Int) -> Int

struct MacHooks: Sendable {
    let post: VaultPost
    let saved: VaultKey
    static let current = OSAllocatedUnfairLock<MacHooks?>(initialState: nil)
}

@MainActor private enum AccountWindow {
    static var model: Account?
    static var window: NSWindow?

    static func start(_ url: URL, show: Bool) {
        let account = model ?? Account(base: url)
        model = account
        if !show {
            account.start()
            return
        }
        if let window {
            window.makeKeyAndOrderFront(nil)
            account.start()
            return
        }
        let view = AccountView(account: account)
            .tint(Color(nsColor: .systemOrange))
            .frame(minWidth: 440, idealWidth: 480, minHeight: 350, idealHeight: 580)
            .onChange(of: account.enrolled) { _, enrolled in
                guard let window else { return }
                let height: CGFloat = enrolled ? 620 : 390
                var frame = window.frame
                frame.origin.y += frame.height - height
                frame.size.height = height
                window.setFrame(frame, display: true, animate: !NSWorkspace.shared.accessibilityDisplayShouldReduceMotion)
            }
            .onDisappear { account.resetScan() }
        let panel = NSWindow(contentViewController: NSHostingController(rootView: view))
        panel.title = "Cantrip account"
        panel.isReleasedWhenClosed = false
        panel.setContentSize(NSSize(width: 480, height: account.enrolled ? 580 : 350))
        panel.center()
        panel.makeKeyAndOrderFront(nil)
        window = panel
    }
}

@_cdecl("cantrip_account")
public func cantripAccount(_ path: UnsafePointer<CChar>, _ show: Bool, _ post: @escaping VaultPost, _ saved: @escaping VaultKey) {
    MacHooks.current.withLock { $0 = MacHooks(post: post, saved: saved) }
    let url = URL(fileURLWithPath: String(cString: path), isDirectory: true)
    DispatchQueue.main.async { AccountWindow.start(url, show: show) }
}
