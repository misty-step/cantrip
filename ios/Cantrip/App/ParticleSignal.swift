import SwiftUI

struct ParticleSignal: View {
    let time: Double?
    let level: Double
    let silent: Bool
    var live = false
    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(\.colorScheme) private var appearance

    var body: some View {
        let energy = time == nil ? 1.0 : min(1, max(0, level))
        let voice = reduce && time != nil ? 0.7 : sqrt(energy)
        let clock = 1.15 + (reduce ? 0 : (time ?? 0) * (live ? 1.0 : 0.72))
        let gain = live && !reduce ? voice : 1.0
        let quiet = silent && time != nil
        let intensity = reduce ? 0.56 + sqrt(energy) * 0.44 : 1.0
        let inks = appearance == .dark ? Stipple.slate : Stipple.paper
        Canvas(rendersAsynchronously: live) { context, size in
            let sx = size.width / 288
            let sy = size.height / 46
            if quiet {
                var rule = Path()
                for i in -30...30 {
                    let r = 1.4 - 0.03 * Double(abs(i))
                    rule.addEllipse(in: CGRect(x: size.width / 2 + Double(i) * 4 * sx - r,
                                               y: size.height / 2 - r, width: 2*r, height: 2*r))
                }
                #if os(iOS)
                context.fill(rule, with: .color(Color(uiColor: Manaburn.muted)))
                #else
                context.fill(rule, with: .color(.secondary))
                #endif
                return
            }
            let paths = [CGMutablePath(), CGMutablePath(), CGMutablePath()]
            // Sample evenly across all three colors in motion. The cover
            // uses the full print. Conserve ink area as the density changes.
            let step = live ? 2 : 1
            let scale = sqrt(sx * min(sy, 2.55) * Double(step))
            for i in stride(from: 0, to: Stipple.count, by: step) {
                guard let (x, y, radius) = Stipple.point(i, t: clock, voice: voice) else { continue }
                let r = radius * scale
                paths[i % 3].addEllipse(in: CGRect(x: (144 + x) * sx - r, y: (23 + y * gain) * sy - r,
                                                   width: r * 2, height: r * 2))
            }
            context.opacity = intensity
            for (path, hex) in zip(paths, inks) {
                let color = Color(red: Double(hex >> 16) / 255, green: Double(hex >> 8 & 255) / 255,
                                  blue: Double(hex & 255) / 255)
                context.fill(Path(path), with: .color(color))
            }
        }
    }
}

#if os(iOS) && !CANTRIP_WIDGET
/// A slow current for the cover and the link between devices. Its clock
/// lives in this view so no frame can invalidate a note or a navigation bar.
struct AmbientSignal: View {
    @Environment(\.scenePhase) private var scene
    @Environment(\.accessibilityReduceMotion) private var reduce
    @State private var visible = false
    @State private var origin = Date()

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 30, paused: reduce || !visible || scene != .active)) { frame in
            let time = max(0, frame.date.timeIntervalSince(origin))
            ParticleSignal(time: time * 0.41, level: 0.72, silent: false, live: true)
        }
        .onAppear { visible = true }
        .onDisappear { visible = false }
        .accessibilityHidden(true)
    }
}
#endif
