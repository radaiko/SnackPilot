package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.radaiko.gourmetclient.cmp.model.OrderEntry
import dev.radaiko.gourmetclient.cmp.model.OrdersView

/**
 * Bestellungen (`04-ui-ux.md` §3.2): segment tabs, the confirm banner, the card list and the
 * cancel dialog (§4.1). Everything decidable — counts, the banner's plural, the cancellation
 * cutoff, whether a cancel may run — comes from the model; this screen only renders it.
 */
@Composable
fun OrdersScreen(
    view: OrdersView,
    onSelectSegment: (past: Boolean) -> Unit,
    onConfirmAll: () -> Unit,
    onCancelOrder: (OrderEntry) -> Unit,
    modifier: Modifier = Modifier,
) {
    var pendingCancel by remember { mutableStateOf<OrderEntry?>(null) }

    Surface(
        color = MaterialTheme.colorScheme.background,
        modifier = modifier.testTag("orders-screen").fillMaxSize(),
    ) {
        Column(Modifier.fillMaxSize()) {
            SegmentTabs(view = view, onSelectSegment = onSelectSegment)

            // §3.2 item 2: only on the upcoming segment, only with unconfirmed orders.
            val banner = view.unconfirmedBanner
            if (banner != null && !view.pastSelected) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 8.dp)
                        .background(
                            MaterialTheme.colorScheme.tertiaryContainer,
                            RoundedCornerShape(12.dp),
                        )
                        .padding(12.dp)
                        .testTag("confirm-banner"),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = banner,
                        style = MaterialTheme.typography.bodyMedium,
                        fontWeight = FontWeight.SemiBold,
                        modifier = Modifier.testTag("confirm-banner-text"),
                    )
                    Button(
                        onClick = onConfirmAll,
                        enabled = !view.loading,
                        modifier = Modifier.testTag("confirm-all"),
                    ) {
                        Text("Bestätigen", fontWeight = FontWeight.Bold)
                    }
                }
            }

            view.error?.let { message ->
                Text(
                    text = message,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp)
                        .testTag("orders-error"),
                )
            }

            val orders = view.segmentOrders()
            if (view.loading && orders.isNotEmpty()) {
                RefreshBanner(
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    tag = "orders-refreshing",
                )
            }

            when {
                view.loading && orders.isEmpty() -> Box(
                    modifier = Modifier.weight(1f).fillMaxWidth().testTag("orders-loading"),
                    contentAlignment = Alignment.Center,
                ) { CircularProgressIndicator() }

                orders.isEmpty() -> Box(
                    modifier = Modifier.weight(1f).fillMaxWidth().testTag("orders-empty"),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        // §3.2 item 5, per segment.
                        if (view.pastSelected) {
                            "Keine vergangenen Bestellungen"
                        } else {
                            "Keine kommenden Bestellungen"
                        },
                        style = MaterialTheme.typography.bodyMedium,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }

                else -> LazyColumn(
                    modifier = Modifier.weight(1f).fillMaxWidth(),
                    contentPadding = PaddingValues(
                        start = 16.dp,
                        top = 16.dp,
                        end = 16.dp,
                        bottom = fabBottomInset() + 16.dp,
                    ),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(orders, key = { it.positionId }) { order ->
                        OrderCard(
                            order = order,
                            // §4.6: rendered only on the upcoming segment and while no other
                            // cancellation is in flight. The cutoff keeps it visible but greyed out
                            // so the backend-blocked action cannot be triggered.
                            showCancel = !view.pastSelected &&
                                (view.cancelling == null ||
                                    view.cancelling == order.positionId),
                            cancelling = view.cancelling == order.positionId,
                            onCancel = { pendingCancel = order },
                        )
                    }
                }
            }
        }
    }

    val target = pendingCancel
    if (target != null) {
        // §4.1/§3.2: the title and the quoted message are v1's exact copy.
        AlertDialog(
            onDismissRequest = { pendingCancel = null },
            title = { Text("Bestellung stornieren") },
            text = { Text("\"${target.title}\" stornieren?") },
            confirmButton = {
                TextButton(
                    onClick = {
                        pendingCancel = null
                        onCancelOrder(target)
                    },
                    modifier = Modifier.testTag("cancel-confirm"),
                ) { Text("Stornieren", color = MaterialTheme.colorScheme.error) }
            },
            dismissButton = {
                TextButton(onClick = { pendingCancel = null }) { Text("Behalten") }
            },
        )
    }
}

@Composable
private fun SegmentTabs(view: OrdersView, onSelectSegment: (Boolean) -> Unit) {
    Row(Modifier.fillMaxWidth().testTag("orders-segments")) {
        SegmentTab(
            label = "Kommende (${view.upcoming.size})",
            active = !view.pastSelected,
            tag = "segment-upcoming",
            onClick = { onSelectSegment(false) },
            modifier = Modifier.weight(1f),
        )
        SegmentTab(
            label = "Vergangene (${view.past.size})",
            active = view.pastSelected,
            tag = "segment-past",
            onClick = { onSelectSegment(true) },
            modifier = Modifier.weight(1f),
        )
    }
}

@Composable
private fun SegmentTab(
    label: String,
    active: Boolean,
    tag: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = modifier
            .clickable { onClick() }
            .padding(vertical = 14.dp)
            .testTag(tag),
    ) {
        Text(
            label,
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
            color = if (active) {
                MaterialTheme.colorScheme.primary
            } else {
                MaterialTheme.colorScheme.onSurfaceVariant
            },
        )
        Box(
            Modifier
                .padding(top = 6.dp)
                .fillMaxWidth()
                .background(
                    if (active) MaterialTheme.colorScheme.primary else Color.Transparent,
                    RoundedCornerShape(2.dp),
                )
                .size(width = 0.dp, height = 3.dp),
        )
    }
}

@Composable
private fun OrderCard(
    order: OrderEntry,
    showCancel: Boolean,
    cancelling: Boolean,
    onCancel: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(MaterialTheme.colorScheme.surfaceVariant, RoundedCornerShape(12.dp))
            .alpha(if (cancelling) 0.6f else 1f)
            .padding(16.dp)
            .testTag("order-${order.positionId}"),
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Column(Modifier.weight(1f).padding(end = 12.dp)) {
            Text(
                order.dateLabel,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Text(
                order.title,
                fontSize = 11.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = 0.5.sp,
                color = MaterialTheme.colorScheme.primary,
                modifier = Modifier.padding(top = 2.dp),
            )
            Text(
                // §4.6: the dish name the order carries; the title is only the category.
                order.subtitle.ifEmpty { order.title },
                style = MaterialTheme.typography.bodyLarge,
                modifier = Modifier.padding(top = 4.dp),
            )
        }

        Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(
                text = if (order.approved) "Bestätigt" else "Ausstehend",
                fontSize = 11.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier
                    .border(
                        1.dp,
                        if (order.approved) Color(0xFF2E7D32) else Color(0xFFB26A00),
                        RoundedCornerShape(12.dp),
                    )
                    .padding(horizontal = 10.dp, vertical = 4.dp)
                    .testTag("order-status"),
            )
            if (showCancel) {
                if (cancelling) {
                    CircularProgressIndicator(
                        modifier = Modifier
                            .size(20.dp)
                            .testTag("order-cancel-${order.positionId}"),
                        color = MaterialTheme.colorScheme.error,
                    )
                } else {
                    val enabled = !order.cutoff
                    Box(
                        modifier = Modifier
                            .size(32.dp)
                            .alpha(if (enabled) 1f else 0.4f)
                            .clip(CircleShape)
                            .background(
                                if (enabled) MaterialTheme.colorScheme.errorContainer
                                else MaterialTheme.colorScheme.surfaceVariant,
                            )
                            .border(
                                1.dp,
                                if (enabled) MaterialTheme.colorScheme.error
                                else MaterialTheme.colorScheme.onSurfaceVariant,
                                CircleShape,
                            )
                            .clickable(enabled = enabled) { onCancel() }
                            .testTag("order-cancel-${order.positionId}"),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            "✕",
                            fontSize = 16.sp,
                            fontWeight = FontWeight.Bold,
                            color = if (enabled) MaterialTheme.colorScheme.error
                            else MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                }
            }
        }
    }
}
