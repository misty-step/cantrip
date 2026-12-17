import CoreText
import UIKit

/// Manaburn roles shared by the containing app and the insertion keyboard.
/// The extension only bundles the two body faces and the Currents mark.
enum Manaburn {
    static let regular = "IBMPlexSans-Regular"
    static let bold = "IBMPlexSans-SemiBold"
    static let mono = "IBMPlexMono-Regular"
    static let display = "InstrumentSerif-Regular"
    static let italic = "InstrumentSerif-Italic"

    // This PNG is a shared bundle resource, outside the asset catalog.
    static let mark: UIImage = {
        if let path = Bundle.main.path(forResource: "cantrip-currents", ofType: "png"),
           let image = UIImage(contentsOfFile: path) { return image }
        return UIImage(systemName: "waveform") ?? UIImage()
    }()

    // Register in this process only. Catalyst previews supply the same files.
    static func register(
        _ faces: [URL] = Bundle.main.urls(forResourcesWithExtension: "ttf", subdirectory: nil) ?? []
    ) {
        for face in faces {
            CTFontManagerRegisterFontsForURL(face as CFURL, .process, nil)
        }
    }

    private static func pair(_ light: Int, _ dark: Int) -> UIColor {
        UIColor { traits in
            let hex = traits.userInterfaceStyle == .dark ? dark : light
            return UIColor(red: CGFloat(hex >> 16) / 255,
                           green: CGFloat(hex >> 8 & 255) / 255,
                           blue: CGFloat(hex & 255) / 255, alpha: 1)
        }
    }

    static let canvas = pair(0xece7db, 0x0e1115)
    static let surface = pair(0xf3efe5, 0x13171c)
    static let ink = pair(0x1b1a16, 0xece8de)
    static let muted = pair(0x5e5a4f, 0x9aa2ab)
    static let accent = pair(0xd23f1e, 0xe85b3a)
    static let action = pair(0xbb381b, 0xe85b3a)
}
