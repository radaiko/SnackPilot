//! Menus feature service (03-features/menus.md). Menu state, composite keys, TTL fetch,
//! availability-merge refresh, pending-order/cancellation toggles, the ordering cutoff, and
//! the full `submit_orders` pipeline (§6.5: resolve cancellations, cutoff-filter, optimistic
//! update, cancel→addToCart→confirm→refresh, analytics, revert on failure).
use crate::datetime::{is_ordering_cutoff, local_date_key, Clock};
use crate::domain::{MenuCategory, MenuItem, MenuSnapshot, OrderProgress, OrderedMenu};
use crate::error::CoreResult;
use crate::features::{AnalyticsSink, ProgressListener};
use crate::gourmet::parser::detect_category;
use crate::gourmet::provider::GourmetProvider;
use crate::storage::{cache, Kv};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 4-hour menu cache validity (03-features/caching §3.1; v1 constants.ts:9).
const MENU_CACHE_VALIDITY_MS: i64 = 4 * 60 * 60 * 1000;
/// Minimum "Aktualisiere…" banner visibility for the availability refresh (§3.3 step 5).
const DEFAULT_MIN_REFRESH_MS: u64 = 800;
/// Exact cutoff error (menus.md §6.2; v1 menuStore.ts:11).
pub(crate) const ORDERING_CUTOFF_MESSAGE: &str =
    "Bestellung für heute geschlossen (Bestellschluss 9:00)";
/// Submit-failure fallback (menus.md §6.5 step 11).
const SUBMIT_FAILED_MESSAGE: &str = "Bestellung konnte nicht aufgegeben werden";
/// A cancellation that resolved to no live order (§6.5 step 2). Advisory: the
/// rest of the submit still went through, so it must not read as a failure.
const CANCELLATION_UNRESOLVED_MESSAGE: &str =
    "Eine Stornierung konnte nicht zugeordnet werden - bitte Bestellungen prüfen";

pub struct MenuStore {
    gourmet: Arc<GourmetProvider>,
    kv: Arc<dyn Kv>,
    clock: Arc<dyn Clock>,
    inner: Mutex<State>,
    /// Configurable so tests can set 0 (§3.3 min-visibility timer lives in the core).
    min_refresh_ms: u64,
    analytics: Option<Arc<dyn AnalyticsSink>>,
}

#[derive(Default)]
struct State {
    items: Vec<MenuItem>,
    last_fetched: Option<i64>,
    loading: bool,
    refreshing: bool,
    error: Option<String>,
    selected_date: Option<String>, // "YYYY-MM-DD" key
    pending_orders: Vec<String>,   // composite keys, insertion order
    pending_cancellations: Vec<String>,
    order_progress: Option<OrderProgress>,
}

impl MenuStore {
    pub fn new(gourmet: Arc<GourmetProvider>, kv: Arc<dyn Kv>, clock: Arc<dyn Clock>) -> Self {
        Self {
            gourmet,
            kv,
            clock,
            inner: Mutex::new(State::default()),
            min_refresh_ms: DEFAULT_MIN_REFRESH_MS,
            analytics: None,
        }
    }

    /// Attach the analytics sink (order.submitted is emitted from `submit_orders`).
    pub fn with_analytics(mut self, analytics: Arc<dyn AnalyticsSink>) -> Self {
        self.analytics = Some(analytics);
        self
    }

    pub fn order_progress(&self) -> Option<OrderProgress> {
        self.inner.lock().unwrap().order_progress
    }

    #[cfg(test)]
    fn with_min_refresh(mut self, ms: u64) -> Self {
        self.min_refresh_ms = ms;
        self
    }

    /// Composite item key "{id}|{day-key}" (menus.md §1). `day` is already a "YYYY-MM-DD" key.
    fn composite_key(item: &MenuItem) -> String {
        format!("{}|{}", item.id, item.day)
    }

    /// Unique available date keys, sorted ascending (§2 getAvailableDates).
    fn available_dates(items: &[MenuItem]) -> Vec<String> {
        let mut seen = std::collections::BTreeSet::new();
        for it in items {
            seen.insert(it.day.clone());
        }
        seen.into_iter().collect()
    }

    pub fn snapshot(&self) -> MenuSnapshot {
        let s = self.inner.lock().unwrap();
        self.snapshot_locked(&s)
    }

    fn snapshot_locked(&self, s: &State) -> MenuSnapshot {
        MenuSnapshot {
            items: s.items.clone(),
            available_dates: Self::available_dates(&s.items),
            pending_orders: s.pending_orders.clone(),
            pending_cancellations: s.pending_cancellations.clone(),
            loading: s.loading,
            refreshing: s.refreshing,
            error: s.error.clone(),
        }
    }

    pub fn selected_date(&self) -> Option<String> {
        self.inner.lock().unwrap().selected_date.clone()
    }

    pub fn set_selected_date(&self, date_key: String) {
        self.inner.lock().unwrap().selected_date = Some(date_key);
    }

    /// Load `menus_items` from cache; absent/corrupt → no change; does NOT set last_fetched.
    pub fn load_cached_menus(&self) {
        if let Some(items) = cache::load_menus(self.kv.as_ref()) {
            self.inner.lock().unwrap().items = items;
        }
    }

    /// Reset menu state + drop the persisted cache. Called on demo login so cached live menus
    /// don't leak into the demo session (demo-mode §1).
    pub fn reset_for_demo(&self) {
        let mut s = self.inner.lock().unwrap();
        s.items.clear();
        s.last_fetched = None;
        s.selected_date = None;
        s.pending_orders.clear();
        s.pending_cancellations.clear();
        s.error = None;
        let _ = self.kv.remove(cache::MENUS_KEY);
    }

    /// §3.2 — full fetch. Re-entrancy guard + 4h TTL unless `force`.
    pub async fn fetch_menus(&self, force: bool) -> CoreResult<()> {
        {
            let s = self.inner.lock().unwrap();
            if s.loading {
                return Ok(());
            }
            if !force {
                if let Some(lf) = s.last_fetched {
                    if self.clock.now_epoch_ms() - lf < MENU_CACHE_VALIDITY_MS {
                        return Ok(());
                    }
                }
            }
        }
        self.inner.lock().unwrap().loading = true;
        self.inner.lock().unwrap().error = None;

        match self.gourmet.get_menus().await {
            Ok(items) => {
                let now = self.clock.now_epoch_ms();
                // A store answering "no menus" for a week the app already lists is
                // not news: one empty page (a session restore, the 15-minute tick,
                // a second request in quick succession) blanked Menüs and
                // overwrote the cache until the next successful request. A week
                // only becomes empty when it was empty before, so readable data is
                // never lost to a single empty answer — the rule billing already
                // applies to a month. `force` still skips the TTL; it just no
                // longer turns one empty answer into the truth.
                let empty_answer_is_news =
                    !items.is_empty() || self.inner.lock().unwrap().items.is_empty();
                if empty_answer_is_news {
                    {
                        let mut s = self.inner.lock().unwrap();
                        s.items = items.clone();
                        s.last_fetched = Some(now);
                        // §3.2 step 6: auto-select nearest date if the current one has no menus.
                        let dates = Self::available_dates(&s.items);
                        let target = s
                            .selected_date
                            .clone()
                            .unwrap_or_else(|| local_date_key(now));
                        if !dates.contains(&target) {
                            s.selected_date = find_nearest_date(&dates, &target);
                        }
                    }
                    let _ = cache::save_menus(self.kv.as_ref(), &items);
                } else {
                    // Keep the retry clock honest: the empty answer still counts
                    // as an attempt, so the tick does not hammer the store.
                    self.inner.lock().unwrap().last_fetched = Some(now);
                }
                self.inner.lock().unwrap().loading = false;
                Ok(())
            }
            Err(e) => {
                let mut s = self.inner.lock().unwrap();
                s.error = Some(match e.to_string().as_str() {
                    "" => "Menüs konnten nicht geladen werden".to_string(),
                    m => m.to_string(),
                });
                s.loading = false;
                Ok(())
            }
        }
    }

    /// §3.3 — availability-only refresh; merges volatile fields, min-visibility banner.
    pub async fn refresh_availability(&self) -> CoreResult<()> {
        {
            let mut s = self.inner.lock().unwrap();
            if s.refreshing || s.items.is_empty() {
                return Ok(());
            }
            s.refreshing = true;
        }
        let start = std::time::Instant::now();
        let fetched = self.gourmet.get_menus().await;
        // enforce the minimum banner visibility.
        let elapsed = start.elapsed().as_millis() as u64;
        if elapsed < self.min_refresh_ms {
            tokio::time::sleep(Duration::from_millis(self.min_refresh_ms - elapsed)).await;
        }
        match fetched {
            Ok(fresh) => {
                let now = self.clock.now_epoch_ms();
                let merged = {
                    let s = self.inner.lock().unwrap();
                    merge_availability(&s.items, fresh)
                };
                {
                    let mut s = self.inner.lock().unwrap();
                    s.items = merged.clone();
                    s.last_fetched = Some(now);
                    s.refreshing = false;
                }
                let _ = cache::save_menus(self.kv.as_ref(), &merged);
                Ok(())
            }
            Err(_) => {
                // silent failure (§3.3 step 6): only clear the refreshing flag.
                self.inner.lock().unwrap().refreshing = false;
                Ok(())
            }
        }
    }

    /// §6.3 — toggle a menu's pending order/cancellation by (menu_id, date_key).
    /// If the item is currently ordered → toggles a cancellation; else toggles a new order.
    pub fn toggle_pending(
        &self,
        menu_id: String,
        date_key: String,
        orders: &[OrderedMenu],
    ) -> MenuSnapshot {
        let key = format!("{menu_id}|{date_key}");
        {
            let mut s = self.inner.lock().unwrap();
            // A pending selection can always be removed, even after the cutoff.
            let was_pending =
                s.pending_orders.contains(&key) || s.pending_cancellations.contains(&key);
            if was_pending {
                s.pending_orders.retain(|k| *k != key);
                s.pending_cancellations.retain(|k| *k != key);
                return self.snapshot_locked(&s);
            }
            // No new order or new cancellation may start after the cutoff.
            if is_ordering_cutoff(self.clock.as_ref(), &date_key) {
                s.error = Some(ORDERING_CUTOFF_MESSAGE.to_string());
                return self.snapshot_locked(&s);
            }
            // §5: a card displays as ordered when its whole category is ordered
            // that day, not only when its own flag is set. Branching on the raw
            // flag sent a tap on such a card into pending_orders and re-ordered
            // an order that already stood, so the order silently survived.
            let ordered_cats = ordered_categories(&s.items, orders, &date_key);
            let is_ordered = s.items.iter().any(|it| {
                it.id == menu_id && it.day == date_key && is_effectively_ordered(it, &ordered_cats)
            });
            if is_ordered {
                s.pending_cancellations.push(key);
            } else if s
                .items
                .iter()
                .any(|it| it.id == menu_id && it.day == date_key && it.available)
            {
                s.pending_orders.push(key);
            }
        }
        self.snapshot()
    }

    pub fn clear_pending_changes(&self) -> MenuSnapshot {
        {
            let mut s = self.inner.lock().unwrap();
            s.pending_orders.clear();
            s.pending_cancellations.clear();
        }
        self.snapshot()
    }

    /// §6.2 — 09:00 Europe/Vienna ordering cutoff for a date key.
    pub fn is_ordering_cutoff(&self, date_key: &str) -> bool {
        is_ordering_cutoff(self.clock.as_ref(), date_key)
    }

    /// §6.5 — the full submit pipeline. `current_orders` comes from the order store and is
    /// used to resolve pending cancellations to position IDs. The order store is refreshed
    /// by the caller after this returns (v1 does it in step 8; net end state is identical).
    pub async fn submit_orders(
        &self,
        current_orders: &[OrderedMenu],
        progress: Option<Arc<dyn ProgressListener>>,
    ) -> CoreResult<MenuSnapshot> {
        // 1. no-op if nothing pending.
        let (pending_orders, pending_cancellations, items) = {
            let s = self.inner.lock().unwrap();
            (
                s.pending_orders.clone(),
                s.pending_cancellations.clone(),
                s.items.clone(),
            )
        };
        if pending_orders.is_empty() && pending_cancellations.is_empty() {
            return Ok(self.snapshot());
        }

        // Filter cancellations before resolution so closed days cannot enter the batch.
        let mut has_cutoff_blocked = false;
        let eligible_cancellations: Vec<String> = pending_cancellations
            .iter()
            .filter(|key| {
                let (_, day) = split_key(key);
                if self.is_ordering_cutoff(&day) {
                    has_cutoff_blocked = true;
                    false
                } else {
                    true
                }
            })
            .cloned()
            .collect();
        let (cancel_targets, resolved_cancellations, unresolved_cancellations) =
            resolve_cancellation_entries(&items, current_orders, &eligible_cancellations);

        // 3. resolve new orders + 4. cutoff filter.
        let mut allowed: Vec<(String, String)> = Vec::new();
        for key in &pending_orders {
            let (menu_id, date_str) = split_key(key);
            if self.is_ordering_cutoff(&date_str) {
                has_cutoff_blocked = true;
            } else {
                allowed.push((menu_id, date_str));
            }
        }
        if allowed.is_empty() && cancel_targets.is_empty() && has_cutoff_blocked {
            // Nothing eligible to submit: keep every pending selection (blocked or
            // unresolved) and do not reach the backend. Unresolved-only submits still
            // fall through to the 0/0 analytics + refresh path required by §6.5.
            self.inner.lock().unwrap().error =
                submit_error(has_cutoff_blocked, unresolved_cancellations).map(str::to_string);
            return Ok(self.snapshot());
        }

        // 6-8. cancel → add+confirm → refresh. Optimistic updates are applied per
        // phase, only for requests about to be sent, and reverted for anything the
        // send boundary refuses or that fails.
        let mut failure: Option<crate::error::CoreError> = None;
        let mut cancelled_positions: HashSet<String> = HashSet::new();
        if !cancel_targets.is_empty() {
            let mut previous_ordered: Vec<(String, bool)> = Vec::new();
            {
                let mut s = self.inner.lock().unwrap();
                for (key, _) in &resolved_cancellations {
                    if let Some(it) = s
                        .items
                        .iter_mut()
                        .find(|it| format!("{}|{}", it.id, it.day) == *key)
                    {
                        previous_ordered.push((key.clone(), it.ordered));
                        it.ordered = false;
                    }
                }
            }
            self.set_progress(Some(OrderProgress::Cancelling), &progress);
            let outcome = self.gourmet.cancel_orders(cancel_targets).await;
            cancelled_positions = outcome.cancelled.iter().cloned().collect();
            let cancelled_keys: Vec<String> = resolved_cancellations
                .iter()
                .filter(|(_, position_id)| cancelled_positions.contains(position_id))
                .map(|(key, _)| key.clone())
                .collect();
            {
                let mut s = self.inner.lock().unwrap();
                s.pending_cancellations
                    .retain(|key| !cancelled_keys.contains(key));
                for (key, previous) in &previous_ordered {
                    if let Some((_, position_id)) =
                        resolved_cancellations.iter().find(|(k, _)| k == key)
                    {
                        if !cancelled_positions.contains(position_id) {
                            if let Some(it) = s
                                .items
                                .iter_mut()
                                .find(|it| format!("{}|{}", it.id, it.day) == *key)
                            {
                                it.ordered = *previous;
                            }
                        }
                    }
                }
            }
            has_cutoff_blocked |= !outcome.blocked.is_empty();
            if let Some(e) = outcome.error {
                failure = Some(e);
            }
        }

        let mut ordered_pairs: Vec<(String, String)> = Vec::new();
        if failure.is_none() {
            // The cancellation phase may have crossed 09:00: re-filter before add.
            let mut currently_allowed: Vec<(String, String)> = Vec::new();
            for (menu_id, date_key) in allowed {
                if self.is_ordering_cutoff(&date_key) {
                    has_cutoff_blocked = true;
                } else {
                    currently_allowed.push((menu_id, date_key));
                }
            }
            allowed = currently_allowed;
            if !allowed.is_empty() {
                let allowed_keys: Vec<String> = allowed
                    .iter()
                    .map(|(menu_id, date_key)| format!("{menu_id}|{date_key}"))
                    .collect();
                {
                    let mut s = self.inner.lock().unwrap();
                    for it in s.items.iter_mut() {
                        if allowed_keys.contains(&format!("{}|{}", it.id, it.day)) {
                            it.ordered = true;
                        }
                    }
                }
                self.set_progress(Some(OrderProgress::Adding), &progress);
                let add_outcome = self.gourmet.add_to_cart(allowed.clone()).await;
                has_cutoff_blocked |= !add_outcome.blocked.is_empty();
                ordered_pairs = add_outcome.ordered.clone();
                let ordered_keys: Vec<String> = ordered_pairs
                    .iter()
                    .map(|(menu_id, date_key)| format!("{menu_id}|{date_key}"))
                    .collect();
                {
                    let mut s = self.inner.lock().unwrap();
                    // Add was accepted: clear new-order pending entries now, before
                    // confirm, so a confirm failure cannot resend AddToMenuesCart.
                    s.pending_orders.retain(|key| !ordered_keys.contains(key));
                    for it in s.items.iter_mut() {
                        let key = format!("{}|{}", it.id, it.day);
                        if allowed_keys.contains(&key) && !ordered_keys.contains(&key) {
                            it.ordered = false;
                        }
                    }
                }
                if let Some(e) = add_outcome.error {
                    failure = Some(e);
                } else if !ordered_keys.is_empty() {
                    self.set_progress(Some(OrderProgress::Confirming), &progress);
                    if let Err(e) = self.gourmet.confirm_orders().await {
                        failure = Some(e);
                    }
                }
            }
        }
        if failure.is_none() {
            self.set_progress(Some(OrderProgress::Refreshing), &progress);
            self.fetch_menus(true).await?; // swallows its own errors → never throws here
        }

        if let Some(e) = failure {
            // 11. revert the display; only requests that never succeeded stay pending
            // (handled above), blocked and unresolved pending selections remain too.
            self.set_progress(None, &progress);
            self.inner.lock().unwrap().error = Some(match e.to_string().as_str() {
                "" => SUBMIT_FAILED_MESSAGE.to_string(),
                m => m.to_string(),
            });
            if let Ok(fresh) = self.gourmet.get_menus().await {
                let now = self.clock.now_epoch_ms();
                {
                    let mut s = self.inner.lock().unwrap();
                    s.items = fresh.clone();
                    s.last_fetched = Some(now);
                }
                let _ = cache::save_menus(self.kv.as_ref(), &fresh);
            }
            return Ok(self.snapshot());
        }

        // 9. analytics count only the eligible actions actually submitted.
        if let Some(a) = &self.analytics {
            let props = std::collections::HashMap::from([
                ("orderedCount".to_string(), ordered_pairs.len().to_string()),
                (
                    "cancelledCount".to_string(),
                    cancelled_positions.len().to_string(),
                ),
            ]);
            a.track("order.submitted".to_string(), props);
        }

        // 10. finish. The cutoff message wins over the advisory cancellation line.
        self.set_progress(None, &progress);
        self.inner.lock().unwrap().error =
            submit_error(has_cutoff_blocked, unresolved_cancellations).map(str::to_string);
        Ok(self.snapshot())
    }

    fn set_progress(
        &self,
        phase: Option<OrderProgress>,
        progress: &Option<Arc<dyn ProgressListener>>,
    ) {
        self.inner.lock().unwrap().order_progress = phase;
        if let Some(p) = progress {
            p.on_progress(phase);
        }
    }
}

/// §5 — the ordered-categories set for one day: the category of every item of
/// that day that is already ordered, plus the category each of that day's order
/// titles casts to. `Unknown` is left out on purpose: one unclassifiable title
/// would otherwise mark every `UNKNOWN` card of the day as ordered, which both
/// shows a wrong chip and routes taps on unrelated cards into cancellation.
fn ordered_categories(
    items: &[MenuItem],
    orders: &[OrderedMenu],
    date_key: &str,
) -> HashSet<MenuCategory> {
    let mut set = HashSet::new();
    for item in items.iter().filter(|it| it.day == date_key && it.ordered) {
        if item.category != MenuCategory::Unknown {
            set.insert(item.category);
        }
    }
    for order in orders
        .iter()
        .filter(|o| local_date_key(o.date_epoch_ms) == date_key)
    {
        let category = detect_category(&order.title);
        if category != MenuCategory::Unknown {
            set.insert(category);
        }
    }
    set
}

/// §5 — "displays as ordered": the raw flag OR the category is ordered that day.
fn is_effectively_ordered(item: &MenuItem, ordered_categories: &HashSet<MenuCategory>) -> bool {
    item.ordered || ordered_categories.contains(&item.category)
}

/// Whether a stored order is the one a card stands for: same day, and either the
/// same dish title, the category's label, or the category detected in the title.
/// The order title is not always the bare category — a dish order carries the
/// dish name — so matching on the label alone missed real cancellations.
fn order_matches_item(order: &OrderedMenu, item: &MenuItem, date_key: &str) -> bool {
    if local_date_key(order.date_epoch_ms) != date_key {
        return false;
    }
    let title = order.title.trim();
    if title.eq_ignore_ascii_case(item.title.trim())
        || title.eq_ignore_ascii_case(item.category.display())
    {
        return true;
    }
    let category = detect_category(title);
    category != MenuCategory::Unknown && category == item.category
}

/// §6.5 step 2 — pending cancellations → live position IDs. An unresolvable one
/// is still skipped (the rest of the submit must go through), but it is counted
/// so step 10 can say so instead of dropping it without a word. Duplicates
/// collapse: two cards of one category on one day are one order, and sending
/// the same position twice made the second POST hit a gone position and abort
/// the whole batch.
#[cfg(test)]
fn resolve_cancellations(
    items: &[MenuItem],
    orders: &[OrderedMenu],
    pending_cancellations: &[String],
) -> (Vec<String>, usize) {
    let (targets, _, unresolved) =
        resolve_cancellation_entries(items, orders, pending_cancellations);
    (targets.into_iter().map(|(id, _)| id).collect(), unresolved)
}

/// Like [`resolve_cancellations`], but also returns the pending keys that actually
/// resolved to a position ID so a successful submit clears exactly those entries.
/// Targets carry (positionId, Vienna date key) so the send boundary can re-check them.
type ResolvedCancellations = (Vec<(String, String)>, Vec<(String, String)>, usize);

fn resolve_cancellation_entries(
    items: &[MenuItem],
    orders: &[OrderedMenu],
    pending_cancellations: &[String],
) -> ResolvedCancellations {
    let mut targets: Vec<(String, String)> = Vec::new();
    let mut resolved: Vec<(String, String)> = Vec::new();
    let mut unresolved = 0usize;
    for key in pending_cancellations {
        let (menu_id, date_str) = split_key(key);
        let resolved_order = items
            .iter()
            .find(|it| it.id == menu_id && it.day == date_str)
            .and_then(|item| {
                orders
                    .iter()
                    .find(|o| order_matches_item(o, item, &date_str))
            });
        match resolved_order {
            Some(order) => {
                resolved.push((key.clone(), order.position_id.clone()));
                if !targets.iter().any(|(id, _)| *id == order.position_id) {
                    targets.push((order.position_id.clone(), date_str));
                }
            }
            None => unresolved += 1,
        }
    }
    (targets, resolved, unresolved)
}

/// The one error line a finished submit puts on the snapshot: the cutoff message
/// first (v1 parity, and it is the blocking outcome), then the advisory line for
/// cancellations that resolved to nothing, else none.
fn submit_error(cutoff_blocked: bool, unresolved_cancellations: usize) -> Option<&'static str> {
    if cutoff_blocked {
        Some(ORDERING_CUTOFF_MESSAGE)
    } else if unresolved_cancellations > 0 {
        Some(CANCELLATION_UNRESOLVED_MESSAGE)
    } else {
        None
    }
}

/// Split a composite key "menuId|YYYY-MM-DD" into its two parts.
fn split_key(key: &str) -> (String, String) {
    match key.split_once('|') {
        Some((id, date)) => (id.to_string(), date.to_string()),
        None => (key.to_string(), String::new()),
    }
}

/// §3.2 step 6 — closest date on-or-after target, else closest before, else None.
/// `dates` is sorted ascending.
fn find_nearest_date(dates: &[String], target: &str) -> Option<String> {
    if dates.is_empty() {
        return None;
    }
    if let Some(on_or_after) = dates.iter().find(|d| d.as_str() >= target) {
        return Some(on_or_after.clone());
    }
    dates.last().cloned()
}

/// §3.3 step 4 — merge volatile fields by composite key with v1's key-collision quirk.
fn merge_availability(cached: &[MenuItem], fresh: Vec<MenuItem>) -> Vec<MenuItem> {
    // fresh map: last fresh item per key wins (Map.set overwrites).
    let mut fresh_map: HashMap<String, MenuItem> = HashMap::new();
    for it in fresh {
        fresh_map.insert(MenuStore::composite_key(&it), it);
    }
    let mut out = Vec::with_capacity(cached.len());
    for item in cached {
        let key = MenuStore::composite_key(item);
        // only the FIRST cached item per key consumes the fresh entry (then it's removed).
        if let Some(fresh_it) = fresh_map.remove(&key) {
            let mut merged = item.clone();
            merged.available = fresh_it.available;
            merged.ordered = fresh_it.ordered;
            out.push(merged);
        } else {
            out.push(item.clone()); // later duplicates / no fresh counterpart: keep as-is
        }
    }
    // append remaining fresh items (at most one per key survived).
    for (_k, it) in fresh_map {
        out.push(it);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datetime::{FixedClock, SystemClock};
    use crate::domain::{Credentials, MenuCategory};
    use crate::gourmet::api::GourmetApi;
    use crate::http::{CapturingTransport, HttpResponse, RequestBody};
    use crate::storage::MemoryKv;

    /// Wrap a live GourmetApi in a provider (stores now take `Arc<GourmetProvider>`).
    fn gp(api: Arc<GourmetApi>) -> Arc<GourmetProvider> {
        Arc::new(GourmetProvider::new(api, Arc::new(SystemClock)))
    }

    const G_LOGIN_PAGE: &str = include_str!("../../tests/fixtures/gourmet/login-page.html");
    const G_LOGIN_OK: &str = include_str!("../../tests/fixtures/gourmet/login-success.html");
    const MENUS_0: &str = include_str!("../../tests/fixtures/gourmet/menus-page-0.html");
    const MENUS_1: &str = include_str!("../../tests/fixtures/gourmet/menus-page-1.html");
    const ORDERS_PAGE: &str = include_str!("../../tests/fixtures/gourmet/orders-page.html");
    const ORDERS_EDIT: &str =
        include_str!("../../tests/fixtures/gourmet/orders-page-edit-mode.html");

    fn ok(body: &str) -> HttpResponse {
        HttpResponse {
            status: 200,
            headers: vec![],
            body: body.into(),
        }
    }

    fn item(id: &str, day: &str, available: bool, ordered: bool) -> MenuItem {
        MenuItem {
            id: id.into(),
            day: day.into(),
            title: "MENÜ I".into(),
            subtitle: "s".into(),
            allergens: vec![],
            available,
            ordered,
            category: MenuCategory::Menu1,
            price: String::new(),
        }
    }

    fn open_clock() -> Arc<dyn Clock> {
        Arc::new(FixedClock {
            epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
        })
    }

    struct ManualClock(std::sync::atomic::AtomicI64);
    impl ManualClock {
        fn new(epoch_ms: i64) -> Arc<Self> {
            Arc::new(Self(std::sync::atomic::AtomicI64::new(epoch_ms)))
        }
        fn set(&self, epoch_ms: i64) {
            self.0.store(epoch_ms, std::sync::atomic::Ordering::SeqCst);
        }
    }
    impl Clock for ManualClock {
        fn now_epoch_ms(&self) -> i64 {
            self.0.load(std::sync::atomic::Ordering::SeqCst)
        }
    }

    async fn logged_in_gourmet_with_clock(
        t: &Arc<CapturingTransport>,
        clock: Arc<dyn Clock>,
    ) -> Arc<GourmetProvider> {
        t.queue_response(ok(G_LOGIN_PAGE));
        t.queue_response(ok(G_LOGIN_OK));
        let api = Arc::new(GourmetApi::with_clock(t.clone(), clock.clone()));
        api.login(Credentials {
            username: "u".into(),
            password: "p".into(),
        })
        .await
        .unwrap();
        Arc::new(GourmetProvider::new(api, clock))
    }

    async fn logged_in_gourmet(t: &Arc<CapturingTransport>) -> Arc<GourmetProvider> {
        logged_in_gourmet_with_clock(t, open_clock()).await
    }

    fn order(position_id: &str, epoch_ms: i64, title: &str) -> OrderedMenu {
        OrderedMenu {
            position_id: position_id.into(),
            eating_cycle_id: "ec".into(),
            date_epoch_ms: epoch_ms,
            title: title.into(),
            subtitle: String::new(),
            approved: true,
        }
    }

    fn item_in(id: &str, day: &str, category: MenuCategory) -> MenuItem {
        MenuItem {
            category,
            ..item(id, day, true, false)
        }
    }

    /// §5: a card displays as ordered when its category is ordered that day, so a
    /// tap on the sibling card must queue a cancellation — not a second order.
    /// @req REQ-SCR-01
    #[test]
    fn toggle_pending_cancels_when_the_category_stands_ordered() {
        let t = Arc::new(CapturingTransport::new());
        let g = gp(Arc::new(GourmetApi::new(t.clone())));
        let store = MenuStore::new(g, Arc::new(MemoryKv::new()), open_clock());
        store.inner.lock().unwrap().items = vec![
            item_in("menu-001", "2026-02-10", MenuCategory::Menu1),
            item_in("menu-002", "2026-02-10", MenuCategory::Menu1),
        ];
        // Neither card carries its own flag; the live order list says MENÜ I stands.
        let orders = vec![order("P1", vienna_ms(2026, 2, 10, 8, 0), "MENÜ I")];

        let snap = store.toggle_pending("menu-002".into(), "2026-02-10".into(), &orders);
        assert_eq!(snap.pending_cancellations, ["menu-002|2026-02-10"]);
        assert!(
            snap.pending_orders.is_empty(),
            "tapping an ordered category must never queue another order"
        );

        // Without that order the same card is a plain new order again.
        let snap = store.toggle_pending("menu-001".into(), "2026-02-10".into(), &[]);
        assert_eq!(snap.pending_orders, ["menu-001|2026-02-10"]);
    }

    /// One order, one cancellation: two cards of a category resolve to the same
    /// position, and a repeat would hit a position that is already gone.
    /// @req REQ-SCR-01
    #[test]
    fn two_cards_of_one_category_send_one_cancel_and_unresolved_ones_are_counted() {
        let items = vec![
            item_in("menu-001", "2026-02-10", MenuCategory::Menu1),
            item_in("menu-002", "2026-02-10", MenuCategory::Menu1),
        ];
        let orders = vec![order("P1", vienna_ms(2026, 2, 10, 8, 0), "MENÜ I")];
        let pending = vec![
            "menu-001|2026-02-10".to_string(),
            "menu-002|2026-02-10".to_string(),
        ];
        let (ids, unresolved) = resolve_cancellations(&items, &orders, &pending);
        assert_eq!(ids, ["P1"]);
        assert_eq!(unresolved, 0);

        // A key whose card is gone, and one whose day has no order, cannot cancel.
        let pending = vec![
            "menu-404|2026-02-10".to_string(),
            "menu-001|2026-02-11".to_string(),
        ];
        let (ids, unresolved) = resolve_cancellations(&items, &orders, &pending);
        assert!(ids.is_empty());
        assert_eq!(
            unresolved, 2,
            "a cancellation that resolves to nothing is counted, not dropped"
        );
    }

    /// An order named after the dish still belongs to that card: matching only the
    /// category label missed the cancellation entirely.
    /// @req REQ-SCR-01
    #[test]
    fn an_order_named_after_its_dish_resolves_to_its_card() {
        let mut dish = item_in("menu-001", "2026-02-10", MenuCategory::Menu1);
        dish.title = "Faschierter Braten mit Erdäpfelpüree".into();
        let orders = vec![order(
            "P1",
            vienna_ms(2026, 2, 10, 8, 0),
            "Faschierter Braten mit Erdäpfelpüree",
        )];
        let (ids, unresolved) = resolve_cancellations(
            &[dish.clone()],
            &orders,
            &["menu-001|2026-02-10".to_string()],
        );
        assert_eq!(ids, ["P1"]);
        assert_eq!(unresolved, 0);
    }

    /// The advisory line for a dropped cancellation never displaces the v1 cutoff
    /// message, and a clean submit says nothing.
    #[test]
    fn submit_error_prefers_the_cutoff_message() {
        assert_eq!(submit_error(false, 0), None);
        assert_eq!(
            submit_error(false, 2),
            Some(CANCELLATION_UNRESOLVED_MESSAGE)
        );
        assert_eq!(submit_error(true, 0), Some(ORDERING_CUTOFF_MESSAGE));
        assert_eq!(submit_error(true, 2), Some(ORDERING_CUTOFF_MESSAGE));
    }

    #[tokio::test]
    async fn fetch_menus_populates_and_caches_and_sets_last_fetched() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let store = MenuStore::new(g, kv.clone(), Arc::new(SystemClock));
        t.queue_response(ok(MENUS_0));
        t.queue_response(ok(MENUS_1));
        store.fetch_menus(false).await.unwrap();
        let snap = store.snapshot();
        assert!(!snap.items.is_empty());
        assert!(cache::load_menus(kv.as_ref()).is_some());
        // second fetch within 4h TTL is a no-op (no new network requests).
        let n = t.requests().len();
        store.fetch_menus(false).await.unwrap();
        assert_eq!(t.requests().len(), n);
    }

    /// A background answer with no menus never blanks a week the app already
    /// lists (the screen showed "Keine Menüs für diesen Tag" after a session
    /// restore came back empty), and it never overwrites the cache. The user's
    /// own forced refresh still accepts the empty answer.
    #[tokio::test]
    async fn an_empty_answer_does_not_blank_a_known_week() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let store = MenuStore::new(g, kv.clone(), Arc::new(SystemClock));
        t.queue_response(ok(MENUS_0));
        t.queue_response(ok(MENUS_1));
        store.fetch_menus(false).await.unwrap();
        let week = store.snapshot();
        assert!(!week.items.is_empty(), "the first fetch lists the week");

        // Non-forced: the empty page is not news.
        t.queue_response(ok(
            r#"<html><body><span id="btnHeaderLogout"></span>Keine Menüs</body></html>"#,
        ));
        store.fetch_menus(false).await.unwrap();
        assert_eq!(store.snapshot().items, week.items);
        assert_eq!(
            cache::load_menus(kv.as_ref()).map(|items| items.len()),
            Some(week.items.len()),
            "the cache keeps the week"
        );

        // Forced means "skip the TTL", and the automatic tick uses it too: it
        // must not accept the empty answer either.
        t.queue_response(ok(
            r#"<html><body><span id="btnHeaderLogout"></span>Keine Menüs</body></html>"#,
        ));
        t.queue_response(ok(
            r#"<html><body><span id="btnHeaderLogout"></span>Keine Menüs</body></html>"#,
        ));
        store.fetch_menus(true).await.unwrap();
        assert_eq!(store.snapshot().items, week.items);

        // A week that was empty to begin with accepts an empty answer.
        let empty_store = MenuStore::new(
            logged_in_gourmet(&t).await,
            kv.clone(),
            Arc::new(SystemClock),
        );
        t.queue_response(ok(
            r#"<html><body><span id="btnHeaderLogout"></span>Keine Menüs</body></html>"#,
        ));
        empty_store.fetch_menus(false).await.unwrap();
        assert!(empty_store.snapshot().items.is_empty());
    }

    #[tokio::test]
    async fn toggle_pending_moves_between_orders_and_cancellations() {
        let t = Arc::new(CapturingTransport::new());
        let g = gp(Arc::new(GourmetApi::new(t.clone())));
        let store = MenuStore::new(g, Arc::new(MemoryKv::new()), open_clock());
        store.inner.lock().unwrap().items = vec![
            // Distinct categories: §5 marks a whole category ordered for the day,
            // so two Menu1 cards would not isolate the two branches this covers.
            item("menu-001", "2026-02-10", true, false), // not ordered → toggling adds a new order
            MenuItem {
                category: MenuCategory::Menu2,
                ..item("menu-002", "2026-02-10", true, true) // ordered → a cancellation
            },
        ];
        let snap = store.toggle_pending("menu-001".into(), "2026-02-10".into(), &[]);
        assert_eq!(snap.pending_orders, ["menu-001|2026-02-10"]);
        let snap = store.toggle_pending("menu-002".into(), "2026-02-10".into(), &[]);
        assert_eq!(snap.pending_cancellations, ["menu-002|2026-02-10"]);
        // toggling menu-001 again removes it.
        let snap = store.toggle_pending("menu-001".into(), "2026-02-10".into(), &[]);
        assert!(snap.pending_orders.is_empty());
    }

    #[test]
    fn merge_availability_updates_first_and_appends_new() {
        let cached = vec![
            item("a", "2026-02-10", false, false),
            item("a", "2026-02-11", false, false),
        ];
        let fresh = vec![
            item("a", "2026-02-10", true, true),  // updates the first
            item("b", "2026-02-10", true, false), // brand new → appended
        ];
        let merged = merge_availability(&cached, fresh);
        let first = merged
            .iter()
            .find(|i| i.id == "a" && i.day == "2026-02-10")
            .unwrap();
        assert!(first.available && first.ordered); // volatile fields updated
        assert!(merged.iter().any(|i| i.id == "b")); // new appended
        assert_eq!(merged.len(), 3);
    }

    #[test]
    fn find_nearest_prefers_on_or_after() {
        let dates = vec!["2026-02-09".to_string(), "2026-02-11".to_string()];
        assert_eq!(
            find_nearest_date(&dates, "2026-02-10").as_deref(),
            Some("2026-02-11")
        );
        assert_eq!(
            find_nearest_date(&dates, "2026-02-12").as_deref(),
            Some("2026-02-11")
        );
        assert_eq!(find_nearest_date(&[], "x"), None);
    }

    #[tokio::test]
    async fn cutoff_delegates_to_datetime() {
        let ms = chrono_tz::Europe::Vienna
            .with_ymd_and_hms(2026, 2, 10, 10, 0, 0)
            .single()
            .unwrap()
            .timestamp_millis();
        use chrono::TimeZone;
        let store = MenuStore::new(
            gp(Arc::new(GourmetApi::new(Arc::new(
                CapturingTransport::new(),
            )))),
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock { epoch_ms: ms }),
        );
        assert!(store.is_ordering_cutoff("2026-02-10")); // today after 09:00
        assert!(!store.is_ordering_cutoff("2026-02-11")); // future
    }

    #[tokio::test]
    async fn refresh_availability_merges_with_zero_min_visibility() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let store =
            MenuStore::new(g, Arc::new(MemoryKv::new()), Arc::new(SystemClock)).with_min_refresh(0);
        // seed cached items so refresh (not full fetch) runs.
        store.inner.lock().unwrap().items = vec![item("menu-001", "2026-02-10", false, false)];
        t.queue_response(ok(MENUS_0));
        t.queue_response(ok(MENUS_1));
        store.refresh_availability().await.unwrap();
        assert!(!store.snapshot().refreshing);
        assert!(!store.snapshot().items.is_empty());
    }

    // ---- submit_orders (§6.5) ----

    use crate::features::{AnalyticsSink, ProgressListener};
    use std::sync::Mutex as StdMutex;

    type RecordedEvent = (String, Vec<(String, String)>);

    #[derive(Default)]
    struct RecordingAnalytics {
        events: StdMutex<Vec<RecordedEvent>>,
    }
    impl AnalyticsSink for RecordingAnalytics {
        fn track(&self, event: String, props: std::collections::HashMap<String, String>) {
            let mut v: Vec<(String, String)> = props.into_iter().collect();
            v.sort();
            self.events.lock().unwrap().push((event, v));
        }
    }

    struct NoopProgress;
    impl ProgressListener for NoopProgress {
        fn on_progress(&self, _phase: Option<crate::domain::OrderProgress>) {}
    }

    fn vienna_ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
        use chrono::TimeZone;
        chrono_tz::Europe::Vienna
            .with_ymd_and_hms(y, mo, d, h, mi, 0)
            .single()
            .unwrap()
            .timestamp_millis()
    }

    /// @req REQ-SCR-01
    #[test]
    fn unavailable_or_unknown_card_cannot_be_queued() {
        let t = Arc::new(CapturingTransport::new());
        let store = MenuStore::new(
            gp(Arc::new(GourmetApi::new(t))),
            Arc::new(MemoryKv::new()),
            open_clock(),
        );
        store.inner.lock().unwrap().items = vec![item("menu-001", "2026-02-10", false, false)];
        let snapshot = store.toggle_pending("menu-001".into(), "2026-02-10".into(), &[]);
        assert!(snapshot.pending_orders.is_empty());
        let snapshot = store.toggle_pending("missing".into(), "2026-02-10".into(), &[]);
        assert!(snapshot.pending_orders.is_empty());
    }

    /// @req REQ-SCR-01
    #[tokio::test]
    async fn queued_cancellation_at_cutoff_is_retained_and_never_sent() {
        let t = Arc::new(CapturingTransport::new());
        let clock = ManualClock::new(vienna_ms(2026, 2, 10, 8, 0));
        let store = MenuStore::new(
            gp(Arc::new(GourmetApi::new(t.clone()))),
            Arc::new(MemoryKv::new()),
            clock.clone(),
        );
        store.inner.lock().unwrap().items = vec![item("menu-001", "2026-02-10", true, true)];
        let orders = vec![order("P1", vienna_ms(2026, 2, 10, 8, 0), "MENÜ I")];
        store.toggle_pending("menu-001".into(), "2026-02-10".into(), &orders);
        clock.set(vienna_ms(2026, 2, 10, 9, 0));
        let snapshot = store.submit_orders(&orders, None).await.unwrap();
        assert!(
            t.requests().is_empty(),
            "late cancellation must not reach the backend"
        );
        assert_eq!(snapshot.pending_cancellations, ["menu-001|2026-02-10"]);
        assert!(snapshot.items[0].ordered);
        assert_eq!(snapshot.error.as_deref(), Some(ORDERING_CUTOFF_MESSAGE));
    }

    /// @req REQ-SCR-01
    #[tokio::test]
    async fn mixed_batch_submits_only_open_actions_and_keeps_blocked_pending() {
        let t = Arc::new(CapturingTransport::new());
        let clock = ManualClock::new(vienna_ms(2026, 2, 10, 8, 0));
        let g = logged_in_gourmet_with_clock(&t, clock.clone()).await;
        let analytics = Arc::new(RecordingAnalytics::default());
        let store = MenuStore::new(g, Arc::new(MemoryKv::new()), clock.clone())
            .with_analytics(analytics.clone());
        let mut blocked = item_in("menu-001", "2026-02-10", MenuCategory::Menu1);
        blocked.ordered = true;
        let new_future = item_in("menu-002", "2026-02-11", MenuCategory::Menu1);
        let mut cancel_future = item_in("menu-003", "2026-02-11", MenuCategory::Menu2);
        cancel_future.ordered = true;
        store.inner.lock().unwrap().items = vec![blocked, new_future, cancel_future];
        let orders = vec![
            order("POS-001", vienna_ms(2026, 2, 10, 8, 0), "MENÜ I"),
            order("POS-002", vienna_ms(2026, 2, 11, 8, 0), "MENÜ II"),
        ];
        store.toggle_pending("menu-001".into(), "2026-02-10".into(), &orders);
        store.toggle_pending("menu-002".into(), "2026-02-11".into(), &orders);
        store.toggle_pending("menu-003".into(), "2026-02-11".into(), &orders);
        clock.set(vienna_ms(2026, 2, 10, 9, 0));

        t.queue_response(ok(ORDERS_EDIT)); // cancel form lookup
        t.queue_response(ok("<html>cancelled</html>")); // cancel POS-002
        t.queue_response(ok(r#"{"success":true}"#)); // add future order
        t.queue_response(ok(ORDERS_PAGE)); // confirm check (no toggle)
        t.queue_response(ok(MENUS_0)); // refresh page 0
        t.queue_response(ok(MENUS_1)); // refresh page 1

        let snap = store.submit_orders(&orders, None).await.unwrap();
        assert_eq!(snap.error.as_deref(), Some(ORDERING_CUTOFF_MESSAGE));
        assert_eq!(
            snap.pending_cancellations,
            ["menu-001|2026-02-10"],
            "only the blocked cancellation remains pending"
        );
        assert!(snap.pending_orders.is_empty());

        let reqs = t.requests();
        let cancel_posts: Vec<_> = reqs
            .iter()
            .filter(|r| r.url == crate::gourmet::GOURMET_CANCEL_POSITION_URL)
            .collect();
        assert_eq!(cancel_posts.len(), 1);
        match &cancel_posts[0].body {
            Some(RequestBody::Form(fields)) => {
                assert_eq!(fields[0].1, "POS-002");
                assert!(
                    fields
                        .iter()
                        .all(|(k, v)| !k.contains("POS-001") && v != "POS-001"),
                    "blocked position must not appear in the request"
                );
            }
            other => panic!("expected form body, got {other:?}"),
        }
        let add = reqs
            .iter()
            .find(|r| r.url.contains("AddToMenuesCart"))
            .expect("eligible new order posted");
        match &add.body {
            Some(RequestBody::Json(body)) => {
                let v: serde_json::Value = serde_json::from_str(body).unwrap();
                assert_eq!(v["dates"].as_array().unwrap().len(), 1);
                assert_eq!(v["dates"][0]["date"], "02-11-2026");
                assert_eq!(v["dates"][0]["menuIds"], serde_json::json!(["menu-002"]));
            }
            other => panic!("expected json body, got {other:?}"),
        }
        let events = analytics.events.lock().unwrap();
        assert_eq!(events.len(), 1);
        let props: HashMap<_, _> = events[0].1.iter().cloned().collect();
        assert_eq!(props["orderedCount"], "1");
        assert_eq!(props["cancelledCount"], "1");
    }

    /// @req REQ-SCR-01
    #[tokio::test]
    async fn blocked_category_cancellation_restores_the_original_raw_flag() {
        let t = Arc::new(CapturingTransport::new());
        let clock = ManualClock::new(vienna_ms(2026, 2, 10, 8, 59));
        let g = logged_in_gourmet_with_clock(&t, clock.clone()).await;
        let store = MenuStore::new(g, Arc::new(MemoryKv::new()), clock.clone());
        store.inner.lock().unwrap().items = vec![item("menu-001", "2026-02-11", true, false)];
        let orders = vec![order("P1", vienna_ms(2026, 2, 11, 8, 0), "MENÜ I")];
        store.toggle_pending("menu-001".into(), "2026-02-11".into(), &orders);
        t.queue_response(ok(ORDERS_EDIT));
        t.queue_response(HttpResponse {
            status: 500,
            headers: vec![],
            body: String::new(),
        });
        t.on_request(move || clock.set(vienna_ms(2026, 2, 10, 9, 0)));
        let snapshot = store.submit_orders(&orders, None).await.unwrap();
        assert!(snapshot
            .pending_cancellations
            .contains(&"menu-001|2026-02-11".to_string()));
        assert!(
            !snapshot
                .items
                .iter()
                .find(|i| i.id == "menu-001")
                .unwrap()
                .ordered
        );
    }

    #[tokio::test]
    async fn submit_no_op_when_nothing_pending() {
        let t = Arc::new(CapturingTransport::new());
        let store = MenuStore::new(
            gp(Arc::new(GourmetApi::new(t.clone()))),
            Arc::new(MemoryKv::new()),
            Arc::new(SystemClock),
        );
        store.submit_orders(&[], None).await.unwrap();
        assert_eq!(t.requests().len(), 0);
    }

    #[tokio::test]
    async fn submit_all_cutoff_blocked_sets_error_and_keeps_pending() {
        let t = Arc::new(CapturingTransport::new());
        let g = gp(Arc::new(GourmetApi::new(t.clone())));
        let store = MenuStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 10, 0),
            }),
        );
        store.inner.lock().unwrap().pending_orders = vec!["menu-001|2026-02-10".into()];
        let snap = store.submit_orders(&[], None).await.unwrap();
        assert_eq!(snap.error.as_deref(), Some(ORDERING_CUTOFF_MESSAGE));
        assert_eq!(snap.pending_orders, ["menu-001|2026-02-10"]); // NOT cleared
        assert_eq!(t.requests().len(), 0);
    }

    #[tokio::test]
    async fn submit_new_order_adds_confirms_refreshes_and_emits_analytics() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let analytics = Arc::new(RecordingAnalytics::default());
        let store = MenuStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
            }),
        )
        .with_analytics(analytics.clone());
        store.inner.lock().unwrap().pending_orders = vec!["menu-001|2026-02-15".into()];

        t.queue_response(ok(r#"{"success":true}"#)); // addToCart
        t.queue_response(ok(ORDERS_PAGE)); // confirm GET (editMode="True" → no toggle)
        t.queue_response(ok(MENUS_0));
        t.queue_response(ok(MENUS_1));

        let snap = store
            .submit_orders(&[], Some(Arc::new(NoopProgress)))
            .await
            .unwrap();
        assert!(snap.pending_orders.is_empty());
        assert!(snap.error.is_none());
        assert_eq!(store.order_progress(), None);

        let events = analytics.events.lock().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].0, "order.submitted");
        let props: HashMap<_, _> = events[0].1.iter().cloned().collect();
        assert_eq!(props.get("orderedCount").map(|s| s.as_str()), Some("1"));
        assert_eq!(props.get("cancelledCount").map(|s| s.as_str()), Some("0"));
    }

    #[tokio::test]
    async fn submit_failure_reverts_and_sets_error() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let store = MenuStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
            }),
        );
        store.inner.lock().unwrap().items = vec![item("menu-001", "2026-02-15", true, false)];
        store.inner.lock().unwrap().pending_orders = vec!["menu-001|2026-02-15".into()];

        t.queue_response(ok(r#"{"success":false,"message":"nope"}"#)); // addToCart fails
        t.queue_response(ok(MENUS_0)); // revert get_menus page 0
        t.queue_response(ok(MENUS_1)); // revert get_menus page 1

        let snap = store.submit_orders(&[], None).await.unwrap();
        assert_eq!(snap.error.as_deref(), Some("Add to cart failed: nope"));
        assert_eq!(
            snap.pending_orders,
            ["menu-001|2026-02-15"],
            "a failed action remains pending for retry or removal"
        );
        assert_eq!(store.order_progress(), None);
    }
}
