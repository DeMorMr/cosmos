package com.cosmos.kt.ui.screens

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cosmos.kt.data.TransferModalState
import com.cosmos.kt.ui.theme.CosmosColors
import com.cosmos.kt.ui.theme.InterFont

@Composable
fun TransferModal(
    state: TransferModalState,
    onDismiss: () -> Unit,
    onCopied: () -> Unit,
    onInputChange: (String) -> Unit,
    onSubmitImport: () -> Unit,
) {
    val clipboard = LocalClipboardManager.current

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color(0x99000000))
            .clickable(
                interactionSource = remember { MutableInteractionSource() },
                indication = null,
                onClick = onDismiss,
            ),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier
                .width(330.dp)
                .clip(RoundedCornerShape(22.dp))
                .background(CosmosColors.ModalBg)
                .clickable(
                    interactionSource = remember { MutableInteractionSource() },
                    indication = null,
                    onClick = {},
                )
                .padding(20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            when (state) {
                is TransferModalState.Export -> {
                    Text(
                        text = state.title,
                        color = CosmosColors.White,
                        fontFamily = InterFont,
                        fontWeight = FontWeight.Bold,
                        fontSize = 17.sp,
                    )
                    Text(
                        text = "${state.trackCount} треков · ${state.link.length} симв.",
                        color = CosmosColors.TextMuted,
                        fontFamily = InterFont,
                        fontSize = 12.sp,
                    )
                    if (state.qr != null) {
                        val side = state.qr.side
                        val bits = state.qr.bits
                        Box(
                            modifier = Modifier
                                .size(220.dp)
                                .clip(RoundedCornerShape(14.dp))
                                .background(CosmosColors.White),
                        ) {
                            Canvas(modifier = Modifier.fillMaxSize()) {
                                val total = side + 6f
                                val cell = minOf(size.width, size.height) / total
                                val ox = (size.width - cell * side) * 0.5f
                                val oy = (size.height - cell * side) * 0.5f
                                val cw = cell + 0.4f
                                for (y in 0 until side) {
                                    for (x in 0 until side) {
                                        val idx = y * side + x
                                        if (idx < bits.length && bits[idx] == '1') {
                                            drawRect(
                                                color = CosmosColors.BgBase,
                                                topLeft = Offset(ox + x * cell, oy + y * cell),
                                                size = Size(cw, cw),
                                            )
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        Text(
                            text = "Слишком много треков для QR — скопируй ссылку ниже.",
                            color = CosmosColors.TextSecondary,
                            fontFamily = InterFont,
                            fontSize = 12.sp,
                        )
                    }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .clip(CircleShape)
                            .background(if (state.copied) CosmosColors.Success else CosmosColors.White)
                            .clickable {
                                clipboard.setText(AnnotatedString(state.link))
                                onCopied()
                            }
                            .padding(vertical = 10.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = if (state.copied) "Скопировано ✓" else "Скопировать ссылку cosmos://",
                            color = if (state.copied) CosmosColors.White else CosmosColors.TextDark,
                            fontFamily = InterFont,
                            fontWeight = FontWeight.Bold,
                            fontSize = 13.sp,
                        )
                    }
                }

                is TransferModalState.Import -> {
                    Text(
                        text = "Импорт cosmos://",
                        color = CosmosColors.White,
                        fontFamily = InterFont,
                        fontWeight = FontWeight.Bold,
                        fontSize = 17.sp,
                    )
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .heightIn(min = 40.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .background(Color(0x66000000))
                            .padding(horizontal = 12.dp, vertical = 10.dp),
                    ) {
                        Text(
                            text = when {
                                state.input.isEmpty() -> "Нажми «Вставить» из буфера"
                                state.input.length > 64 -> "${state.input.take(44)}… (${state.input.length} симв.)"
                                else -> state.input
                            },
                            color = if (state.input.isEmpty()) CosmosColors.TextMuted else CosmosColors.White,
                            fontFamily = InterFont,
                            fontSize = 12.sp,
                        )
                    }
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .clip(CircleShape)
                                .background(CosmosColors.BgPill)
                                .clickable {
                                    clipboard.getText()?.text?.trim()?.let(onInputChange)
                                }
                                .padding(vertical = 9.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text("Вставить", color = CosmosColors.White, fontFamily = InterFont, fontSize = 12.5.sp)
                        }
                        Box(
                            modifier = Modifier
                                .weight(1f)
                                .clip(CircleShape)
                                .background(if (state.busy) Color(0x80FFFFFF) else CosmosColors.White)
                                .clickable(enabled = !state.busy, onClick = onSubmitImport)
                                .padding(vertical = 9.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                if (state.busy) "..." else "Импорт",
                                color = CosmosColors.TextDark,
                                fontFamily = InterFont,
                                fontWeight = FontWeight.Bold,
                                fontSize = 13.sp,
                            )
                        }
                    }
                    state.statusOk?.let {
                        Text(it, color = CosmosColors.Success, fontFamily = InterFont, fontSize = 12.sp)
                    }
                    state.statusErr?.let {
                        Text(it, color = CosmosColors.Danger, fontFamily = InterFont, fontSize = 12.sp)
                    }
                }
            }
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(CircleShape)
                    .background(CosmosColors.BgPill)
                    .clickable(onClick = onDismiss)
                    .padding(vertical = 9.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = "Закрыть",
                    color = CosmosColors.TextSecondary,
                    fontFamily = InterFont,
                    fontWeight = FontWeight.Medium,
                    fontSize = 12.5.sp,
                )
            }
        }
    }
}
