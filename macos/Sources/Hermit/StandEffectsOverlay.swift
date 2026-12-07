import SwiftUI

struct StandOverlayState {
    var zaWarudoRemaining: Int = 0
    var zaWarudoInvoker: String = ""
    var kingCrimsonFlash: Bool = false
    var menacingActive: Bool = false
    var shakePhase: CGFloat = 0
}

struct StandEffectsOverlay: View {
    let state: StandOverlayState

    var body: some View {
        ZStack {
            // /za-warudo: SwiftUI TimelineView + Canvas expanding time-stop ripples + countdown
            if state.zaWarudoRemaining > 0 {
                TimelineView(.animation) { timeline in
                    let t = timeline.date.timeIntervalSinceReferenceDate
                    Canvas { context, size in
                        let center = CGPoint(x: size.width / 2, y: size.height / 2)
                        for i in 0..<4 {
                            let phase = (t * 0.8 + Double(i) * 0.25).truncatingRemainder(dividingBy: 1.0)
                            let radius = phase * max(size.width, size.height) * 0.75
                            let rect = CGRect(
                                x: center.x - radius,
                                y: center.y - radius,
                                width: radius * 2,
                                height: radius * 2
                            )
                            context.stroke(
                                Path(ellipseIn: rect),
                                with: .color(HermitTheme.purple.opacity((1.0 - phase) * 0.55)),
                                lineWidth: 2
                            )
                        }
                    }
                    .background(Color.black.opacity(0.42))
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
                }

                VStack(spacing: 10) {
                    Text("ZA WARUDO")
                        .font(HermitTheme.monoFont(size: 32, weight: .black))
                        .foregroundStyle(.white)
                        .tracking(4)

                    Text("TIME STOPPED BY \(state.zaWarudoInvoker.uppercased())")
                        .font(HermitTheme.monoFont(size: 11, weight: .semibold))
                        .foregroundStyle(HermitTheme.purple)

                    Text("\(state.zaWarudoRemaining)s")
                        .font(HermitTheme.monoFont(size: 46, weight: .bold))
                        .monospacedDigit()
                        .foregroundStyle(.white)
                        .padding(.horizontal, 26)
                        .padding(.vertical, 10)
                        .liquidGlassCard(cornerRadius: 16, highlighted: true)
                }
                .allowsHitTesting(false)
            }

            // /king-crimson: Animated crimson glitch scanlines + time-erased flash
            if state.kingCrimsonFlash {
                TimelineView(.animation) { timeline in
                    let t = timeline.date.timeIntervalSinceReferenceDate
                    Canvas { context, size in
                        for i in 0..<12 {
                            let y = CGFloat(((t * 240 + Double(i) * 53).truncatingRemainder(dividingBy: Double(max(1, size.height)))))
                            let h = CGFloat(6 + (i % 4) * 5)
                            let rect = CGRect(x: 0, y: y, width: size.width, height: h)
                            context.fill(Path(rect), with: .color(HermitTheme.crimson.opacity(0.22)))
                        }
                    }
                    .background(HermitTheme.crimson.opacity(0.24))
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
                }

                VStack(spacing: 6) {
                    Text("KING CRIMSON")
                        .font(HermitTheme.monoFont(size: 28, weight: .black))
                        .foregroundStyle(HermitTheme.crimson)
                        .tracking(4)
                    Text("TIME ERASED")
                        .font(HermitTheme.monoFont(size: 12, weight: .bold))
                        .foregroundStyle(.white)
                }
                .allowsHitTesting(false)
                .transition(.opacity)
            }

            // /menacing: Rising floating purple ゴゴゴゴ particles via TimelineView + Canvas
            if state.menacingActive {
                TimelineView(.animation) { timeline in
                    let t = timeline.date.timeIntervalSinceReferenceDate
                    Canvas { context, size in
                        let positions: [(Double, Double, Double, Double)] = [
                            (0.12, 0.78, 36, -12),
                            (0.26, 0.30, 48, 8),
                            (0.45, 0.82, 34, -8),
                            (0.66, 0.25, 52, 12),
                            (0.82, 0.74, 40, -10),
                            (0.90, 0.38, 34, 6)
                        ]
                        for (idx, item) in positions.enumerated() {
                            let drift = sin(t * 2.2 + Double(idx)) * 12.0
                            let rise = ((t * 28.0 + Double(idx) * 20.0).truncatingRemainder(dividingBy: 80.0))
                            let x = size.width * item.0 + drift
                            let y = size.height * item.1 - rise
                            let text = Text("ゴ")
                                .font(.system(size: item.2, weight: .black))
                                .foregroundStyle(HermitTheme.purple.opacity(0.85))
                            context.draw(text, at: CGPoint(x: x, y: y))
                        }
                    }
                    .ignoresSafeArea()
                    .allowsHitTesting(false)
                }
                .transition(.opacity)
            }
        }
    }
}
