import AppKit
import SwiftUI
import os

public typealias VaultPost = @convention(c) @Sendable (
    UnsafePointer<CChar>, UnsafeRawPointer, Int, UnsafeMutableRawPointer, Int
) -> Int
public typealias VaultKey = @convention(c) @Sendable (Int32, UnsafeMutableRawPointer, Int) -> Int

public typealias Inbox = @convention(c) @Sendable (UnsafeRawPointer?, Int) -> Void

struct MacHooks: Sendable {
    let post: VaultPost
    let saved: VaultKey
    let inbox: Inbox

    static func publish(_ notes: [SharedNote]) {
        guard let receive = current.withLock({ $0?.inbox }) else { return }
        guard !notes.isEmpty else { receive(nil, 0); return }
        struct Version: Encodable { let label, text: String }
        struct Note: Encodable {
            let id, title: String
            let timestamp: UInt64
            let versions: [Version]
        }
        let snapshot = notes.map { note in
            Note(id: note.id, title: note.title, timestamp: UInt64(max(0, note.date.timeIntervalSince1970 * 1000)),
                 versions: note.versions.map { Version(label: note.label($0), text: note.texts[$0] ?? "") })
        }
        guard let data = try? JSONEncoder().encode(snapshot) else { receive(nil, 0); return }
        data.withUnsafeBytes { receive($0.baseAddress, $0.count) }
    }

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
public func cantripAccount(_ path: UnsafePointer<CChar>, _ show: Bool, _ post: @escaping VaultPost, _ saved: @escaping VaultKey, _ inbox: @escaping Inbox) {
    MacHooks.current.withLock { $0 = MacHooks(post: post, saved: saved, inbox: inbox) }
    let url = URL(fileURLWithPath: String(cString: path), isDirectory: true)
    DispatchQueue.main.async { AccountWindow.start(url, show: show) }
}

@_cdecl("cantrip_open_note")
public func openNote(_ identifier: UnsafePointer<CChar>) {
    let id = String(cString: identifier)
    DispatchQueue.main.async {
        guard let account = AccountWindow.model, account.notes.contains(where: { $0.id == id }) else { return }
        AccountWindow.start(account.base, show: true)
        account.requestedNote = id
    }
}
