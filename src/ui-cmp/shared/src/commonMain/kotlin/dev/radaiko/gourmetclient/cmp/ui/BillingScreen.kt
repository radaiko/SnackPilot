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
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.PagerSnapDistance
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowLeft
import androidx.compose.material.icons.automirrored.filled.KeyboardArrowRight
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.snapshotFlow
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
import dev.radaiko.gourmetclient.cmp.model.BillingMonth
import dev.radaiko.gourmetclient.cmp.model.BillingPage
import dev.radaiko.gourmetclient.cmp.model.BillingView
import kotlinx.coroutines.flow.distinctUntilChanged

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
    Surface(
        color = MaterialTheme.colorScheme.background,
        modifier = modifier.testTag("billing-screen").fillMaxSize(),
    ) {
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

            if (view.loading && view.entries.isNotEmpty()) {
                RefreshBanner(
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    tag = "billing-refreshing",
                )
            }

            if (view.months.isEmpty()) {
                BillingPageBody(
                    page = pageFromView(view),
                    loading = view.loading,
                    modifier = Modifier.weight(1f).fillMaxWidth(),
                )
            } else {
                val months = view.months
                val initial = months.indexOfFirst { it.offset == view.selectedOffset }.coerceAtLeast(0)
                val pagerState = rememberPagerState(
                    initialPage = initial,
                    pageCount = { months.size },
                )
                val currentSelected by rememberUpdatedState(view.selectedOffset)
                val currentMonths by rememberUpdatedState(months)
                val currentOnSelect by rememberUpdatedState(onSelectMonth)

                // One page per month, from the model's cached snapshot: the neighbouring page
                // already has its own rows, so a swipe never waits on the network.
                LaunchedEffect(pagerState) {
                    snapshotFlow { pagerState.settledPage }
                        .distinctUntilChanged()
                        .collect { index ->
                            val month = currentMonths.getOrNull(index) ?: return@collect
                            if (month.offset != currentSelected) currentOnSelect(month.offset)
                        }
                }
                LaunchedEffect(view.selectedOffset, months) {
                    val index = months.indexOfFirst { it.offset == view.selectedOffset }
                    if (index >= 0 && pagerState.settledPage != index && !pagerState.isScrollInProgress) {
                        pagerState.scrollToPage(index)
                    }
                }

                HorizontalPager(
                    state = pagerState,
                    modifier = Modifier.weight(1f).fillMaxWidth().testTag("billing-pager"),
                    flingBehavior = PagerDefaults.flingBehavior(
                        state = pagerState,
                        pagerSnapDistance = PagerSnapDistance.atMost(1),
                    ),
                    beyondViewportPageCount = 1,
                    key = { months[it].offset },
                ) { index ->
                    val month = months[index]
                    val page = view.pages.firstOrNull { it.offset == month.offset }
                        ?: if (month.offset == view.selectedOffset) {
                            pageFromView(view)
                        } else {
                            BillingPage(offset = month.offset)
                        }
                    BillingPageBody(
                        page = page,
                        loading = view.loading && month.offset == view.selectedOffset,
                        modifier = Modifier.fillMaxSize(),
                    )
                }
            }
        }
    }
}

private fun pageFromView(view: BillingView) = BillingPage(
    offset = view.selectedOffset,
    gesamtLabel = view.gesamtLabel,
    belege = view.belege,
    zuschussLabel = view.zuschussLabel,
    showZuschuss = view.showZuschuss,
    entries = view.entries,
)

@Composable
private fun BillingPageBody(
    page: BillingPage,
    loading: Boolean,
    modifier: Modifier = Modifier,
) {
    when {
        loading && page.entries.isEmpty() -> Box(
            modifier.fillMaxWidth().testTag("billing-loading"),
            contentAlignment = Alignment.Center,
        ) { CircularProgressIndicator(color = MaterialTheme.colorScheme.primary) }

        page.entries.isEmpty() -> Box(
            modifier.fillMaxWidth().testTag("billing-empty"),
            contentAlignment = Alignment.Center,
        ) {
            Text(
                "Keine Abrechnungsdaten für diesen Monat",
                fontSize = 16.sp,
                textAlign = TextAlign.Center,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }

        else -> Column(modifier) {
            SummaryBar(page = page)
            LazyColumn(
                modifier = Modifier.fillMaxWidth(),
                contentPadding = PaddingValues(
                    start = 16.dp,
                    top = 16.dp,
                    end = 16.dp,
                    bottom = fabBottomInset() + 16.dp,
                ),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(page.entries, key = { it.id }) { entry ->
                    BillCard(entry)
                }
            }
        }
    }
}

@Composable
private fun MonthSelector(
    months: List<BillingMonth>,
    selected: Int,
    onSelect: (Int) -> Unit,
) {
    if (months.isEmpty()) return
    val index = months.indexOfFirst { it.offset == selected }.coerceAtLeast(0)
    val current = months.getOrNull(index) ?: return
    val newer = months.getOrNull(index - 1)
    val older = months.getOrNull(index + 1)

    Surface(
        color = if (usesPillTabBar()) {
            MaterialTheme.colorScheme.surface.copy(alpha = 0.70f)
        } else {
            MaterialTheme.colorScheme.surface
        },
        modifier = Modifier.fillMaxWidth().testTag("billing-month-surface"),
    ) {
        Column(Modifier.fillMaxWidth()) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 8.dp, vertical = 4.dp)
                    .testTag("billing-months"),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                IconButton(
                    onClick = { newer?.let { onSelect(it.offset) } },
                    enabled = newer != null,
                    modifier = Modifier.size(44.dp).testTag("month-newer"),
                ) {
                    Icon(
                        Icons.AutoMirrored.Filled.KeyboardArrowLeft,
                        contentDescription = "Neuerer Monat",
                        tint = if (newer != null) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.outlineVariant
                        },
                    )
                }
                Text(
                    text = current.label,
                    fontSize = 18.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = MaterialTheme.colorScheme.onSurface,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                    modifier = Modifier.weight(1f).testTag("billing-month-label"),
                )
                IconButton(
                    onClick = { older?.let { onSelect(it.offset) } },
                    enabled = older != null,
                    modifier = Modifier.size(44.dp).testTag("month-older"),
                ) {
                    Icon(
                        Icons.AutoMirrored.Filled.KeyboardArrowRight,
                        contentDescription = "Älterer Monat",
                        tint = if (older != null) {
                            MaterialTheme.colorScheme.primary
                        } else {
                            MaterialTheme.colorScheme.outlineVariant
                        },
                    )
                }
            }
            // §3.3 item 1: a hairline under the whole selector, not per chip.
            HorizontalDivider(color = MaterialTheme.colorScheme.outlineVariant)
        }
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
private fun SummaryBar(page: BillingPage) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 4.dp)
            .background(MaterialTheme.colorScheme.secondaryContainer, RoundedCornerShape(12.dp))
            .padding(vertical = 12.dp)
            .testTag("billing-summary"),
        horizontalArrangement = Arrangement.SpaceEvenly,
    ) {
        SummaryColumn("Gesamt", page.gesamtLabel, MaterialTheme.colorScheme.onSurface)
        SummaryColumn("Belege", page.belege.toString(), MaterialTheme.colorScheme.onSurface)
        // §3.3: rendered only when there is a subsidy to show.
        if (page.showZuschuss) {
            SummaryColumn("Zuschuss", page.zuschussLabel, Color(0xFF2E7D32))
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
