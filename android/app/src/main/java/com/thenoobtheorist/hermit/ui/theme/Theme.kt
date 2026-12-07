package com.thenoobtheorist.hermit.ui.theme

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.withTransform
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

object HermitColors {
    val Background = Color(0xFF111114)
    val Surface = Color(0xFF19191E)
    val SurfaceElevated = Color(0xFF202027)
    val Border = Color(0xFF27272A)
    val Purple = Color(0xFF8B5CF6)
    val PurpleLight = Color(0xFFC4B5FD)
    val TextPrimary = Color(0xFFF4F4F5)
    val TextSecondary = Color(0xFFA1A1AA)
    val Crimson = Color(0xFFEF4444)
    val Amber = Color(0xFFF59E0B)
}

val HermitMono = FontFamily.Monospace

private val DarkPalette = darkColorScheme(
    primary = HermitColors.Purple,
    background = HermitColors.Background,
    surface = HermitColors.Surface,
    onPrimary = Color.White,
    onBackground = HermitColors.TextPrimary,
    onSurface = HermitColors.TextPrimary
)

@Composable
fun HermitTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = DarkPalette,
        content = content
    )
}

/**
 * Custom vector badge matching `assets/badges/creator_hammer.svg`:
 * retro cartoon-outlined steel builder's hammer angled over an isometric Hermit Purple studded block,
 * rendered inside a glowing purple `CREATOR` pill.
 */
@Composable
fun CreatorBadgePill(modifier: Modifier = Modifier) {
    val shape = RoundedCornerShape(50)
    Row(
        modifier = modifier
            .shadow(elevation = 8.dp, shape = shape, ambientColor = HermitColors.Purple, spotColor = HermitColors.Purple)
            .background(
                brush = Brush.linearGradient(
                    listOf(Color(0xFF9333EA), HermitColors.Purple)
                ),
                shape = shape
            )
            .border(1.dp, HermitColors.PurpleLight.copy(alpha = 0.75f), shape)
            .padding(horizontal = 7.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp)
    ) {
        CreatorHammerBlockCanvas(modifier = Modifier.size(14.dp))
        Text(
            text = "CREATOR",
            color = Color.White,
            fontSize = 10.sp,
            fontFamily = HermitMono,
            fontWeight = FontWeight.Bold,
            letterSpacing = 0.6.sp
        )
    }
}

@Composable
fun CreatorHammerBlockCanvas(modifier: Modifier = Modifier) {
    Canvas(modifier = modifier) {
        val sx = size.width / 64f
        val sy = size.height / 64f

        // Centered Isometric Hermit Purple Block
        val topFace = Path().apply {
            moveTo(32f * sx, 10f * sy)
            lineTo(54f * sx, 22f * sy)
            lineTo(32f * sx, 34f * sy)
            lineTo(10f * sx, 22f * sy)
            close()
        }
        drawPath(topFace, Color(0xFFA78BFA))
        drawPath(topFace, Color(0xFF09090B), style = Stroke(width = 1.2f))

        val leftFace = Path().apply {
            moveTo(10f * sx, 22f * sy)
            lineTo(32f * sx, 34f * sy)
            lineTo(32f * sx, 54f * sy)
            lineTo(10f * sx, 42f * sy)
            close()
        }
        drawPath(leftFace, Color(0xFF7C3AED))
        drawPath(leftFace, Color(0xFF09090B), style = Stroke(width = 1.2f))

        val rightFace = Path().apply {
            moveTo(54f * sx, 22f * sy)
            lineTo(32f * sx, 34f * sy)
            lineTo(32f * sx, 54f * sy)
            lineTo(54f * sx, 42f * sy)
            close()
        }
        drawPath(rightFace, Color(0xFF5B21B6))
        drawPath(rightFace, Color(0xFF09090B), style = Stroke(width = 1.2f))

        val studs = listOf(32f to 16.5f, 21f to 22f, 43f to 22f, 32f to 27.5f)
        for ((cx, cy) in studs) {
            drawOval(
                color = Color(0xFFDDD6FE),
                topLeft = Offset((cx - 4.4f) * sx, (cy - 2.4f) * sy),
                size = Size(8.8f * sx, 4.8f * sy)
            )
        }

        // Upright Wooden Handle
        val handle = Path().apply {
            moveTo(28.2f * sx, 20f * sy)
            lineTo(35.8f * sx, 20f * sy)
            quadraticTo(38.5f * sx, 40f * sy, 36.8f * sx, 58.5f * sy)
            lineTo(27.2f * sx, 58.5f * sy)
            quadraticTo(25.5f * sx, 40f * sy, 28.2f * sx, 20f * sy)
            close()
        }
        drawPath(handle, Color(0xFFB88352))
        drawPath(handle, Color(0xFF09090B), style = Stroke(width = 1.2f))

        // Steel Claw Hammer Head
        val head = Path().apply {
            moveTo(10f * sx, 14.5f * sy)
            quadraticTo(16f * sx, 5.5f * sy, 31f * sx, 5.5f * sy)
            lineTo(40f * sx, 5.5f * sy)
            lineTo(40f * sx, 8.2f * sy)
            lineTo(45.5f * sx, 8.2f * sy)
            lineTo(45.5f * sx, 6f * sy)
            lineTo(53.5f * sx, 6f * sy)
            lineTo(53.5f * sx, 15.5f * sy)
            lineTo(45.5f * sx, 15.5f * sy)
            lineTo(45.5f * sx, 13.3f * sy)
            lineTo(40f * sx, 13.3f * sy)
            lineTo(40f * sx, 15.2f * sy)
            lineTo(25f * sx, 11.5f * sy)
            quadraticTo(17f * sx, 10f * sy, 11.5f * sx, 16f * sy)
            close()
        }
        drawPath(head, Color(0xFFD4D4D8))
        drawPath(head, Color(0xFF09090B), style = Stroke(width = 1.2f))
    }
}
