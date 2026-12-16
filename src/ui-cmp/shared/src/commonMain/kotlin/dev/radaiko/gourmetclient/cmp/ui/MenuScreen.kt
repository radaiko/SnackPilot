package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.PagerDefaults
import androidx.compose.foundation.pager.PagerSnapDistance
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import dev.radaiko.gourmetclient.cmp.model.MenuDish
import dev.radaiko.gourmetclient.cmp.model.MenusView
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch

/**
 * The menus screen: day strip across the top, the selected day's dishes below, and the order bar
 * at the bottom. State is hoisted — this renders the view the bridge produced and reports taps,
 * which is what makes the golden tests and the Maestro flows possible.
 *
 * Every string that is not a label-chrome comes from the core: headings (`MENÜ I`), prices
 * (`6,00 €`), error texts. Nothing is formatted here.
 */
@Composable
fun MenuScreen(
    view: MenusView,
    onSelectDay: (String) -> Unit,
    onToggleItem: (MenuDish) -> Unit,
    onSubmit: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val dates = view.availableDates
    val day = view.selectedDay ?: dates.firstOrNull()
    val dishes = day?.let { view.dishesFor(it) } ?: emptyList()
    val pagerState = rememberPagerState(
        initialPage = dates.indexOf(day).coerceAtLeast(0),
        pageCount = { dates.size },
    )
    val scope = rememberCoroutineScope()
    var notifiedDay by remember { mutableStateOf(day) }
    val currentDates by rememberUpdatedState(dates)

    // A day selected elsewhere (refresh, a notification, or the day strip) moves the pager.
    LaunchedEffect(dates, day) {
        val index = dates.indexOf(day)
        if (index >= 0 && pagerState.currentPage != index) {
            pagerState.scrollToPage(index)
        }
    }
    // Only a settled page selects a day: a drag that springs back never changes the selection.
    // The pager keeps its own page while the bridge action catches up, so a single swipe never
    // fires twice or gets pulled back by an older polled view.
    LaunchedEffect(pagerState, dates) {
        snapshotFlow { pagerState.settledPage }.distinctUntilChanged().collect { page ->
            val selected = currentDates.getOrNull(page) ?: return@collect
            if (selected != notifiedDay) {
                notifiedDay = selected
                onSelectDay(selected)
            }
        }
    }
    LaunchedEffect(day) { notifiedDay = day }

    Surface(
        color = MaterialTheme.colorScheme.background,
        modifier = modifier.testTag("menu-screen").fillMaxSize(),
    ) {
        Box(Modifier.fillMaxSize()) {
        Column(Modifier.fillMaxSize()) {
            Row(
                modifier = Modifier.fillMaxWidth().padding(start = 16.dp, top = 12.dp, end = 16.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Menüplan",
                    style = MaterialTheme.typography.headlineSmall,
                    fontWeight = FontWeight.SemiBold,
                )
                if (view.demoMode) {
                    Text(
                        text = "Demo",
                        style = MaterialTheme.typography.labelMedium,
                        color = MaterialTheme.colorScheme.primary,
                        modifier = Modifier.testTag("demo-badge"),
                    )
                }
            }

            LazyRow(
                modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(view.availableDates, key = { it }) { date ->
                    DayChip(
                        date = date,
                        selected = date == day,
                        onClick = {
                            notifiedDay = date
                            onSelectDay(date)
                            val index = dates.indexOf(date)
                            if (index >= 0) scope.launch { pagerState.animateScrollToPage(index) }
                        },
                    )
                }
            }

            view.error?.let { message ->
                Text(
                    text = message,
                    color = MaterialTheme.colorScheme.error,
                    modifier = Modifier.padding(horizontal = 16.dp)
                        .testTag("menu-error"),
                )
            }

            // §3.1: cached dishes stay on screen while an operation or refresh is running.
            if (view.orderProgress != null) {
                OrderProgressBanner(
                    progress = view.orderProgress,
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                )
            } else if (view.busy && dishes.isNotEmpty()) {
                RefreshBanner(
                    modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
                    tag = "menu-refreshing",
                )
            }

            when {
                !view.loaded || (view.busy && dishes.isEmpty()) -> Box(
                    modifier = Modifier.weight(1f).fillMaxWidth().testTag("menu-loading"),
                    contentAlignment = Alignment.Center,
                ) { CircularProgressIndicator() }

                dates.isEmpty() || dishes.isEmpty() -> Text(
                    // §3.1's empty state, verbatim.
                    text = "Keine Menüs verfügbar",
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(16.dp).testTag("menu-empty"),
                )

                else -> HorizontalPager(
                    state = pagerState,
                    modifier = Modifier.weight(1f).fillMaxWidth().testTag("day-pager"),
                    // One day per gesture, as v1: a hard fling does not skip a day.
                    flingBehavior = PagerDefaults.flingBehavior(
                        state = pagerState,
                        pagerSnapDistance = PagerSnapDistance.atMost(1),
                    ),
                    beyondViewportPageCount = 1,
                    key = { dates[it] },
                ) { page ->
                    val date = dates[page]
                    val pageDishes = view.dishesFor(date)
                    if (pageDishes.isEmpty()) {
                        Text(
                            text = "Keine Menüs verfügbar",
                            style = MaterialTheme.typography.bodyMedium,
                            modifier = Modifier.padding(16.dp).testTag("menu-empty-$date"),
                        )
                    } else {
                        // The floating pill hovers over the list, so the last card needs room to
                        // scroll clear of it: v1 keeps 100dp of list bottom padding for that reason.
                        LazyColumn(
                            modifier = Modifier.fillMaxSize(),
                            contentPadding = PaddingValues(
                                start = 16.dp,
                                top = 16.dp,
                                end = 16.dp,
                                bottom = fabBottomInset() + 56.dp,
                            ),
                            verticalArrangement = Arrangement.spacedBy(10.dp),
                        ) {
                            items(pageDishes, key = { it.id }) { dish ->
                                DishCard(
                                    dish = dish,
                                    cutoff = date == day && view.cutoffSelected,
                                    onToggle = { onToggleItem(dish) },
                                )
                            }
                        }
                    }
                }
            }

        }

        // §3.1 item 4: a floating pill, right 24, clearing the tab bar (80 iOS / 24 Android).
        // It exists only while something is pending and nothing is being submitted, and its label
        // is the model's `fab_label`, so the counting rule lives in Rust, not in the shell.
        if (view.pendingCount > 0 && view.orderProgress == null) {
            Button(
                onClick = onSubmit,
                contentPadding = PaddingValues(horizontal = 24.dp, vertical = 14.dp),
                shape = RoundedCornerShape(28.dp),
                modifier = Modifier
                    .align(Alignment.BottomEnd)
                    .padding(end = 24.dp, bottom = fabBottomInset())
                    .testTag("order-submit"),
            ) {
                Text(
                    text = view.fabLabel,
                    color = MaterialTheme.colorScheme.onPrimary,
                    style = MaterialTheme.typography.bodyLarge,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.testTag("fab-label"),
                )
            }
        }
        }
    }
}

@Composable
private fun DayChip(date: String, selected: Boolean, onClick: () -> Unit) {
    Column(
        horizontalAlignment = Alignment.CenterHorizontally,
        modifier = Modifier
            .testTag("day-chip-$date")
            .clip(RoundedCornerShape(12.dp))
            .background(
                if (selected) MaterialTheme.colorScheme.primary
                else MaterialTheme.colorScheme.surfaceVariant
            )
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 8.dp),
    ) {
        Text(
            text = Weekday.short(date),
            style = MaterialTheme.typography.labelSmall,
            color = if (selected) MaterialTheme.colorScheme.onPrimary
            else MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Text(
            text = Weekday.dayOfMonth(date),
            style = MaterialTheme.typography.titleMedium,
            fontWeight = FontWeight.SemiBold,
            color = if (selected) MaterialTheme.colorScheme.onPrimary
            else MaterialTheme.colorScheme.onSurface,
        )
    }
}

@Composable
private fun DishCard(dish: MenuDish, cutoff: Boolean, onToggle: () -> Unit) {
    val selectedContainer = if (dish.pending) MaterialTheme.colorScheme.primaryContainer
    else MaterialTheme.colorScheme.surfaceVariant
    // A pending choice can always be removed; after the cutoff no new order and no new
    // cancellation may be started because the backend rejects both.
    val enabled = dish.pending || (!cutoff && (dish.ordered || dish.available))
    val badge = when {
        dish.pending -> "Vorgemerkt"
        dish.ordered -> "Bestellt"
        !dish.available -> "Ausverkauft"
        cutoff -> "Geschlossen"
        else -> null
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .testTag("dish-${dish.id}")
            .alpha(if (!enabled && !dish.pending) 0.5f else 1f)
            .clip(RoundedCornerShape(14.dp))
            .background(selectedContainer)
            .clickable(enabled = enabled, onClick = onToggle)
            .padding(14.dp),
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(
                text = dish.categoryLabel,
                style = MaterialTheme.typography.labelMedium,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.primary,
            )
            Text(text = dish.price, style = MaterialTheme.typography.labelLarge)
        }
        if (badge != null) {
            Text(
                text = badge,
                fontSize = 10.sp,
                fontWeight = FontWeight.Bold,
                color = when {
                    dish.pending || dish.ordered -> MaterialTheme.colorScheme.primary
                    !dish.available -> MaterialTheme.colorScheme.error
                    else -> MaterialTheme.colorScheme.tertiary
                },
                modifier = Modifier.padding(top = 6.dp).testTag("dish-badge-${dish.id}"),
            )
        }
        Text(
            text = dish.subtitle,
            style = MaterialTheme.typography.bodyLarge,
            fontWeight = FontWeight.Medium,
            modifier = Modifier.padding(top = 4.dp),
        )
        if (dish.allergens.isNotEmpty()) {
            Text(
                text = "Allergene: " + dish.allergens.joinToString(", "),
                style = MaterialTheme.typography.labelSmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                modifier = Modifier.padding(top = 6.dp),
            )
        }
    }
}

