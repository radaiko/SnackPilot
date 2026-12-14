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
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.radaiko.gourmetclient.cmp.model.BillingEntry
import dev.radaiko.gourmetclient.cmp.model.BillingView

/** The source picker's options, in v1's order (§3.3 item 2). */
private val sourceFilters = listOf(
    "alle" to "Alle",
    "kantine" to "Kantine",
    "automaten" to "Automaten",
)

/**
 * Abrechnung (`04-ui-ux.md` §3.3): month chips, the source chips, the summary bar and the bill
 * cards (§4.7). Every number arrives formatted from Rust, including whether the subsidy column
 * exists at all.
 */
@Composable
fun BillingScreen(
    view: BillingView,
    onSelectMonth: (Int) -> Unit,
    onSelectSource: (String) -> Unit,
    onRefresh: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Surface(modifier = modifier.testTag("billing-screen").fillMaxSize()) {
        if (!view.authenticated) {
            // §3.3: content only with a Gourmet or a Ventopay session.
            Box(Modifier.fillMaxSize().testTag("billing-signed-out"), contentAlignment = Alignment.Center) {
                Text(
                    "Anmeldung erforderlich",
                    fontSize = 16.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            return@Surface
        }

        Column(Modifier.fillMaxSize()) {
            MonthSelector(
                months = view.months,
                selected = view.selectedOffset,
                onSelect = onSelectMonth,
            )
            SourceFilter(selected = view.source, onSelect = onSelectSource)

            view.error?.let { message ->
                Text(
                    text = message,
                    color = MaterialTheme.colorScheme.error,
                    style = MaterialTheme.typography.bodySmall,
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 4.dp)
                        .clickable { onRefresh() }
                        .testTag("billing-error"),
                )
            }

            when {
                view.loading && view.entries.isEmpty() -> Box(
                    Modifier.weight(1f).fillMaxWidth().testTag("billing-loading"),
                    contentAlignment = Alignment.Center,
                ) { CircularProgressIndicator(color = MaterialTheme.colorScheme.primary) }

                view.entries.isEmpty() -> Box(
                    Modifier.weight(1f).fillMaxWidth().testTag("billing-empty"),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        "Keine Abrechnungsdaten für diesen Monat",
                        fontSize = 16.sp,
                        textAlign = TextAlign.Center,
                        color = MaterialTheme.colorScheme.onSurfaceVariant,
                    )
                }

                else -> Column(Modifier.weight(1f)) {
                    SummaryBar(view = view)
                    LazyColumn(
                        modifier = Modifier.fillMaxWidth(),
                        contentPadding = PaddingValues(16.dp),
                        verticalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        items(view.entries, key = { it.id }) { entry ->
                            BillCard(entry)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun MonthSelector(
    months: List<dev.radaiko.gourmetclient.cmp.model.BillingMonth>,
    selected: Int,
    onSelect: (Int) -> Unit,
) {
    if (months.isEmpty()) return
    Column(Modifier.fillMaxWidth()) {
        Row(Modifier.fillMaxWidth().testTag("billing-months")) {
            months.forEach { month ->
                val active = month.offset == selected
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    modifier = Modifier
                        .weight(1f)
                        .clickable { onSelect(month.offset) }
                        .padding(vertical = 14.dp)
                        .testTag("month-${month.offset}"),
                ) {
                    Text(
                        month.label,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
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
                            .height(3.dp)
                            .background(
                                if (active) MaterialTheme.colorScheme.primary else Color.Transparent,
                                RoundedCornerShape(2.dp),
                            ),
                    )
                }
            }
        }
        // §3.3 item 1: a hairline under the whole selector, not per chip.
        HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
    }
}

@Composable
private fun SourceFilter(selected: String, onSelect: (String) -> Unit) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 8.dp)
            .testTag("billing-sources"),
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        sourceFilters.forEach { (key, label) ->
            val active = selected == key
            Surface(
                shape = RoundedCornerShape(20.dp),
                color = if (active) {
                    MaterialTheme.colorScheme.primaryContainer
                } else {
                    MaterialTheme.colorScheme.surfaceVariant
                },
                modifier = Modifier
                    .border(
                        1.dp,
                        if (active) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.outlineVariant
                        },
                        RoundedCornerShape(20.dp),
                    )
                    .clickable { onSelect(key) }
                    .testTag("source-$key"),
            ) {
                Text(
                    label,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = if (active) {
                        MaterialTheme.colorScheme.primary
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
                    modifier = Modifier.padding(horizontal = 14.dp, vertical = 6.dp),
                )
            }
        }
    }
}

@Composable
private fun SummaryBar(view: BillingView) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 4.dp)
            .background(MaterialTheme.colorScheme.secondaryContainer, RoundedCornerShape(12.dp))
            .padding(vertical = 12.dp)
            .testTag("billing-summary"),
        horizontalArrangement = Arrangement.SpaceEvenly,
    ) {
        SummaryColumn("Gesamt", view.gesamtLabel, MaterialTheme.colorScheme.onSurface)
        SummaryColumn("Belege", view.belege.toString(), MaterialTheme.colorScheme.onSurface)
        // §3.3: rendered only when there is a subsidy to show.
        if (view.showZuschuss) {
            SummaryColumn("Zuschuss", view.zuschussLabel, Color(0xFF2E7D32))
        }
    }
}

@Composable
private fun SummaryColumn(label: String, value: String, valueColor: Color) {
    Column(horizontalAlignment = Alignment.CenterHorizontally) {
        Text(
            label,
            fontSize = 11.sp,
            fontWeight = FontWeight.SemiBold,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(value, fontSize = 18.sp, fontWeight = FontWeight.Bold, color = valueColor)
    }
}

/**
 * `BillCard` (§4.7): the header carries both date lines, the source badge and the amount; then
 * either the Gourmet item rows or the Ventopay restaurant line.
 */
@Composable
private fun BillCard(entry: BillingEntry) {
    // v1 toggles the item rows on tap; they are only meaningful for Gourmet bills.
    val expanded = androidx.compose.runtime.remember { androidx.compose.runtime.mutableStateOf(false) }
    val haptics = LocalHapticFeedback.current

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(MaterialTheme.colorScheme.surfaceVariant, RoundedCornerShape(12.dp))
            .clickable(enabled = entry.isGourmet && entry.items.isNotEmpty()) {
                haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                expanded.value = !expanded.value
            }
            .padding(16.dp)
            .testTag("bill-${entry.id}"),
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Column(Modifier.weight(1f)) {
                Text(
                    entry.dateLabel,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = MaterialTheme.colorScheme.onSurface,
                )
                Text(
                    entry.timeLabel,
                    fontSize = 12.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(
                    entry.source.uppercase(),
                    fontSize = 10.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 0.5.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    modifier = Modifier
                        .background(
                            if (entry.isGourmet) {
                                MaterialTheme.colorScheme.primaryContainer
                            } else {
                                Color(0xFFD7F0DD)
                            },
                            RoundedCornerShape(8.dp),
                        )
                        .padding(horizontal = 8.dp, vertical = 2.dp)
                        .testTag("bill-source"),
                )
                Text(
                    entry.amountLabel,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.Bold,
                    color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.testTag("bill-amount"),
                )
            }
        }

        if (entry.isGourmet) {
            if (expanded.value) {
                Column(Modifier.padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    entry.items.forEach { line ->
                        Row(Modifier.fillMaxWidth()) {
                            Text(
                                "${line.count}x",
                                fontSize = 13.sp,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                modifier = Modifier.padding(end = 8.dp),
                            )
                            Text(
                                line.description,
                                fontSize = 14.sp,
                                maxLines = 1,
                                color = MaterialTheme.colorScheme.onSurface,
                                modifier = Modifier.weight(1f),
                            )
                            Text(
                                line.totalLabel,
                                fontSize = 13.sp,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        } else if (entry.description.isNotEmpty()) {
            // §4.7: Ventopay cards never render their transaction items, only the restaurant.
            Text(
                entry.description,
                fontSize = 13.sp,
                maxLines = 1,
                color = MaterialTheme.colorScheme.onSurface,
                modifier = Modifier.padding(top = 12.dp).testTag("bill-restaurant"),
            )
        }
    }
}
