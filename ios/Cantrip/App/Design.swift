import SwiftUI

extension Color {
    static let canvas = Color(uiColor: Manaburn.canvas)
    static let surface = Color(uiColor: Manaburn.surface)
    static let ink = Color(uiColor: Manaburn.ink)
    static let muted = Color(uiColor: Manaburn.muted)
    static let cantrip = Color(uiColor: Manaburn.action)
}

extension Font {
    static let copy = Font.custom(Manaburn.regular, size: 17, relativeTo: .body)
    static let control = Font.custom(Manaburn.bold, size: 17, relativeTo: .headline)
    static let detail = Font.custom(Manaburn.regular, size: 15, relativeTo: .subheadline)
    static let metadata = Font.custom(Manaburn.mono, size: 13, relativeTo: .footnote)
    static let heading = Font.custom(Manaburn.display, size: 32, relativeTo: .title)
}

/// Label and shape scale with Dynamic Type. Recording and playback controls
/// keep their full hit area even at the smallest text size.
struct CantripButton: ButtonStyle {
    var primary = false

    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .font(.control)
            .padding(.horizontal, 20)
            .padding(.vertical, 11)
            .frame(minWidth: primary ? 162 : 44, minHeight: primary ? 54 : 46)
            .foregroundStyle(primary ? Color.canvas : .ink)
            .background(primary ? Color.ink : .surface, in: Capsule())
            .contentShape(Capsule())
            .opacity(enabled ? (configuration.isPressed ? 0.82 : 1) : 0.58)
            .scaleEffect(!reduce && configuration.isPressed ? 0.97 : 1)
            .animation(reduce ? nil : .timingCurve(0.23, 1, 0.32, 1, duration: 0.16),
                       value: configuration.isPressed)
    }
}
