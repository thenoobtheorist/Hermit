import SwiftUI

enum HermitTheme {
    static let background = Color(hex: 0x0E0E12)
    static let glassHighlight = Color.white.opacity(0.09)
    static let border = Color.white.opacity(0.10)
    static let purple = Color(hex: 0x8B5CF6)
    static let purpleGlow = Color(hex: 0x8B5CF6).opacity(0.45)
    static let textPrimary = Color(hex: 0xF4F4F5)
    static let textSecondary = Color(hex: 0xA1A1AA)
    static let crimson = Color(hex: 0xEF4444)
    static let amber = Color(hex: 0xF59E0B)

    /// Native Apple SF Pro UI font
    static func uiFont(size: CGFloat, weight: Font.Weight = .regular) -> Font {
        .system(size: size, weight: weight, design: .default)
    }

    /// Native Apple SF Mono font for handles, discriminators, and timestamps
    static func monoFont(size: CGFloat, weight: Font.Weight = .regular) -> Font {
        .system(size: size, weight: weight, design: .monospaced)
    }
}

extension View {
    /// Tahoe / Liquid Glass card surface using native macOS vibrancy material + specular border.
    func liquidGlassCard(cornerRadius: CGFloat = 12, highlighted: Bool = false) -> some View {
        self
            .background(.ultraThinMaterial, in: RoundedRectangle(cornerRadius: cornerRadius, style: .continuous))
            .overlay(
                RoundedRectangle(cornerRadius: cornerRadius, style: .continuous)
                    .strokeBorder(
                        highlighted ? HermitTheme.purple.opacity(0.6) : HermitTheme.glassHighlight,
                        lineWidth: 1
                    )
            )
    }
}

extension Color {
    init(hex: UInt32, alpha: Double = 1.0) {
        let r = Double((hex >> 16) & 0xFF) / 255.0
        let g = Double((hex >> 8) & 0xFF) / 255.0
        let b = Double(hex & 0xFF) / 255.0
        self.init(.sRGB, red: r, green: g, blue: b, opacity: alpha)
    }
}

/// Custom vector rendering matching `assets/badges/creator_hammer.svg`:
/// upright steel builder's hammer over an isometric Hermit Purple studded block,
/// inside a glowing purple `CREATOR` pill.
struct CreatorBadgePill: View {
    var body: some View {
        HStack(spacing: 4) {
            CreatorHammerBlockIcon()
                .frame(width: 14, height: 14)

            Text("CREATOR")
                .font(HermitTheme.monoFont(size: 10, weight: .bold))
                .tracking(0.6)
                .foregroundStyle(.white)
        }
        .padding(.horizontal, 7)
        .padding(.vertical, 2.5)
        .background(
            Capsule()
                .fill(
                    LinearGradient(
                        colors: [Color(hex: 0x9333EA), HermitTheme.purple],
                        startPoint: .topLeading,
                        endPoint: .bottomTrailing
                    )
                )
        )
        .overlay(
            Capsule()
                .stroke(Color(hex: 0xC4B5FD).opacity(0.75), lineWidth: 1)
        )
        .shadow(color: HermitTheme.purpleGlow, radius: 6, x: 0, y: 0)
    }
}

struct CreatorHammerBlockIcon: View {
    var body: some View {
        Canvas { context, size in
            let sx = size.width / 64.0
            let sy = size.height / 64.0

            func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
                CGPoint(x: x * sx, y: y * sy)
            }

            // Centered Isometric Hermit Purple Block
            var topFace = Path()
            topFace.move(to: pt(32, 10))
            topFace.addLine(to: pt(54, 22))
            topFace.addLine(to: pt(32, 34))
            topFace.addLine(to: pt(10, 22))
            topFace.closeSubpath()
            context.fill(topFace, with: .color(Color(hex: 0xA78BFA)))
            context.stroke(topFace, with: .color(Color(hex: 0x09090B)), lineWidth: 1.2)

            var leftFace = Path()
            leftFace.move(to: pt(10, 22))
            leftFace.addLine(to: pt(32, 34))
            leftFace.addLine(to: pt(32, 54))
            leftFace.addLine(to: pt(10, 42))
            leftFace.closeSubpath()
            context.fill(leftFace, with: .color(Color(hex: 0x7C3AED)))
            context.stroke(leftFace, with: .color(Color(hex: 0x09090B)), lineWidth: 1.2)

            var rightFace = Path()
            rightFace.move(to: pt(54, 22))
            rightFace.addLine(to: pt(32, 34))
            rightFace.addLine(to: pt(32, 54))
            rightFace.addLine(to: pt(54, 42))
            rightFace.closeSubpath()
            context.fill(rightFace, with: .color(Color(hex: 0x5B21B6)))
            context.stroke(rightFace, with: .color(Color(hex: 0x09090B)), lineWidth: 1.2)

            // 4 Clean Studs
            for (cx, cy) in [(32.0, 16.5), (21.0, 22.0), (43.0, 22.0), (32.0, 27.5)] {
                let stud = Path(ellipseIn: CGRect(x: (cx - 4.4) * sx, y: (cy - 2.4) * sy, width: 8.8 * sx, height: 4.8 * sy))
                context.fill(stud, with: .color(Color(hex: 0xDDD6FE)))
                context.stroke(stud, with: .color(Color(hex: 0x09090B)), lineWidth: 0.9)
            }

            // Upright Wooden Handle
            var handle = Path()
            handle.move(to: pt(28.2, 20))
            handle.addLine(to: pt(35.8, 20))
            handle.addQuadCurve(to: pt(36.8, 58.5), control: pt(38.5, 40))
            handle.addLine(to: pt(27.2, 58.5))
            handle.addQuadCurve(to: pt(28.2, 20), control: pt(25.5, 40))
            handle.closeSubpath()
            context.fill(handle, with: .color(Color(hex: 0xB88352)))
            context.stroke(handle, with: .color(Color(hex: 0x09090B)), lineWidth: 1.2)

            // Steel Claw Hammer Head
            var head = Path()
            head.move(to: pt(10, 14.5))
            head.addQuadCurve(to: pt(31, 5.5), control: pt(16, 5.5))
            head.addLine(to: pt(40, 5.5))
            head.addLine(to: pt(40, 8.2))
            head.addLine(to: pt(45.5, 8.2))
            head.addLine(to: pt(45.5, 6))
            head.addLine(to: pt(53.5, 6))
            head.addLine(to: pt(53.5, 15.5))
            head.addLine(to: pt(45.5, 15.5))
            head.addLine(to: pt(45.5, 13.3))
            head.addLine(to: pt(40, 13.3))
            head.addLine(to: pt(40, 15.2))
            head.addLine(to: pt(25, 11.5))
            head.addQuadCurve(to: pt(11.5, 16), control: pt(17, 10))
            head.closeSubpath()
            context.fill(head, with: .color(Color(hex: 0xD4D4D8)))
            context.stroke(head, with: .color(Color(hex: 0x09090B)), lineWidth: 1.2)
        }
    }
}
