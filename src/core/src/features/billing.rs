//! Billing feature service — dual-source (Gourmet + Ventopay) per-month billing
//! (03-features/billing.md, caching.md §3.3). Loading/error reflect the Gourmet fetch
//! only; Ventopay failures are non-blocking (billing §4.2 step 8).
use crate::datetime::Clock;
use crate::domain::{
    Bill, GourmetMonthlyBilling, MonthOption, VentopayMonthlyBilling, VentopayTransaction,
};
use crate::error::CoreResult;
use crate::gourmet::provider::GourmetProvider;
use crate::storage::{cache, Kv};
use crate::ventopay::provider::VentopayProvider;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub struct BillingStore {
    gourmet: Arc<GourmetProvider>,
    ventopay: Arc<VentopayProvider>,
    kv: Arc<dyn Kv>,
    clock: Arc<dyn Clock>,
    gourmet_months: Mutex<HashMap<String, GourmetMonthlyBilling>>,
    ventopay_months: Mutex<HashMap<String, VentopayMonthlyBilling>>,
    loading: Mutex<bool>,
    error: Mutex<Option<String>>,
    /// The first offset past the window the store refused. `None` means the
    /// store has not been asked yet, so one more month is worth offering.
    history_end: Mutex<Option<u8>>,
}

impl BillingStore {
    pub fn new(
        gourmet: Arc<GourmetProvider>,
        ventopay: Arc<VentopayProvider>,
        kv: Arc<dyn Kv>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            gourmet,
            ventopay,
            kv,
            clock,
            gourmet_months: Mutex::new(HashMap::new()),
            ventopay_months: Mutex::new(HashMap::new()),
            loading: Mutex::new(false),
            error: Mutex::new(None),
            history_end: Mutex::new(None),
        }
    }

    /// The month options: the three the store still answers for (offsets 0,1,2,
    /// recomputed from the clock, billing §2), then every older month that is
    /// still on disk, newest first.
    ///
    /// The store addresses a month only as an offset, so three is all it will
    /// ever hand back. History older than that is already cached and nothing
    /// prunes it, so those months are offered from disk — read-only, no request.
    pub fn month_options(&self) -> Vec<MonthOption> {
        let mut options: Vec<MonthOption> = (0u8..=2)
            .map(|offset| {
                let key = cache::month_key_from_offset(self.clock.as_ref(), offset as u32);
                MonthOption {
                    label: cache::month_label(&key),
                    key,
                    offset,
                }
            })
            .collect();
        let oldest = options.last().map(|o| o.key.clone()).unwrap_or_default();
        for key in cache::cached_billing_months(self.kv.as_ref()) {
            if key.as_str() >= oldest.as_str() {
                continue; // still inside the window the store answers for
            }
            let offset = options.len() as u8;
            options.push(MonthOption {
                label: cache::month_label(&key),
                key,
                offset,
            });
        }
        // One month past everything we have, so stepping back asks the store
        // once more and the history keeps growing for as long as it answers.
        // Once it refuses, the offer stops until the next launch.
        if self.history_open() {
            if let Some(next) = options
                .last()
                .and_then(|last| cache::previous_month_key(&last.key))
            {
                let offset = options.len() as u8;
                options.push(MonthOption {
                    label: cache::month_label(&next),
                    key: next,
                    offset,
                });
            }
        }
        options
    }

    /// Whether the store may still have a month before the oldest one offered.
    fn history_open(&self) -> bool {
        self.history_end.lock().unwrap().is_none()
    }

    /// The month key an offset stands for. An offset is the option's position
    /// in [`Self::month_options`], which is why offsets at most 2 are also the
    /// store's own.
    pub fn month_key(&self, offset: u8) -> Option<String> {
        self.month_options()
            .get(offset as usize)
            .map(|option| option.key.clone())
    }

    /// Whether the disk already holds bills for this month key.
    fn cached_has(&self, key: &str) -> bool {
        cache::load_gourmet_billing(self.kv.as_ref(), key).is_some()
            || cache::load_ventopay_billing(self.kv.as_ref(), key).is_some()
    }

    /// Ask the store for one month past its documented window. Bills cache the
    /// month like any other; an empty month is still a month (saved empty, so
    /// it stays offered); a failed request ends the history offer until the next
    /// launch rather than retrying on every step.
    async fn probe_history(&self, offset: u8, key: &str) {
        let result = self.gourmet.get_billings(&offset.to_string()).await;
        match result {
            Ok(bills) => {
                let _ = cache::save_gourmet_billing(self.kv.as_ref(), key, &bills);
                let label = cache::month_label(key);
                let now = self.clock.now_epoch_ms();
                self.gourmet_months.lock().unwrap().insert(
                    key.to_string(),
                    build_gourmet_month(key, &label, bills, now),
                );
            }
            Err(_) => {
                // The store has nothing that far back: stop offering it rather
                // than asking again on every step.
                *self.history_end.lock().unwrap() = Some(offset);
            }
        }
    }

    /// Put a cached month in memory without asking anyone. Used for history the
    /// store no longer answers for.
    fn publish_cached(&self, key: &str) {
        let label = cache::month_label(key);
        if !self.gourmet_months.lock().unwrap().contains_key(key) {
            if let Some(bills) = cache::load_gourmet_billing(self.kv.as_ref(), key) {
                self.gourmet_months
                    .lock()
                    .unwrap()
                    .insert(key.to_string(), build_gourmet_month(key, &label, bills, 0));
            }
        }
        if !self.ventopay_months.lock().unwrap().contains_key(key) {
            if let Some(txs) = cache::load_ventopay_billing(self.kv.as_ref(), key) {
                self.ventopay_months
                    .lock()
                    .unwrap()
                    .insert(key.to_string(), build_ventopay_month(key, &label, txs, 0));
            }
        }
    }

    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }

    pub fn gourmet_month(&self, month_key: &str) -> Option<GourmetMonthlyBilling> {
        self.gourmet_months.lock().unwrap().get(month_key).cloned()
    }

    pub fn ventopay_month(&self, month_key: &str) -> Option<VentopayMonthlyBilling> {
        self.ventopay_months.lock().unwrap().get(month_key).cloned()
    }

    /// Load the three cached window months plus every older cached history month (Gourmet +
    /// Ventopay) into memory, so swiping past the window paints from disk without a request.
    pub fn load_cached_months(&self) {
        let mut keys: Vec<String> = (0u8..=2)
            .map(|offset| cache::month_key_from_offset(self.clock.as_ref(), offset as u32))
            .collect();
        for key in cache::cached_billing_months(self.kv.as_ref()) {
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        for key in keys {
            let label = cache::month_label(&key);
            if let Some(bills) = cache::load_gourmet_billing(self.kv.as_ref(), &key) {
                self.gourmet_months
                    .lock()
                    .unwrap()
                    .insert(key.clone(), build_gourmet_month(&key, &label, bills, 0));
            }
            if let Some(txs) = cache::load_ventopay_billing(self.kv.as_ref(), &key) {
                self.ventopay_months
                    .lock()
                    .unwrap()
                    .insert(key.clone(), build_ventopay_month(&key, &label, txs, 0));
            }
        }
    }

    /// §4.1 Gourmet fetch. Loading/error reflect this fetch only.
    pub async fn fetch_billing(&self, offset: u8, force: bool) -> CoreResult<()> {
        let Some(key) = self.month_key(offset) else {
            return Ok(()); // no such month → silent
        };
        // Whatever is on disk is the month until the store says otherwise: a
        // cache read is instant, the request is not, and the screen must not be
        // empty while it waits.
        self.publish_cached(&key);
        if offset > 2 {
            if self.cached_has(&key) {
                return Ok(());
            }
            // A month the app has never seen: the store's documented window ends
            // at offset 2, so this is a probe. It answers, or the history ends.
            self.probe_history(offset, &key).await;
            return Ok(());
        }
        if *self.loading.lock().unwrap() {
            return Ok(()); // in-flight guard
        }
        // past-month skip: offset != 0 and a non-empty entry already exists — unless `force`
        // (pull-to-refresh), which always re-hits the server so a stale/older cache is replaced.
        if offset != 0 && !force {
            if let Some(m) = self.gourmet_months.lock().unwrap().get(&key) {
                if !m.bills.is_empty() {
                    return Ok(());
                }
            }
        }
        *self.loading.lock().unwrap() = true;
        *self.error.lock().unwrap() = None;

        let result = self.gourmet.get_billings(&offset.to_string()).await;
        match result {
            Ok(bills) => {
                // The store answering empty for a month that already has bills
                // is not news: a second request in quick succession (a swipe
                // one way and back) can come back empty, and writing that over
                // the cache would empty the month for good.
                let known = self
                    .gourmet_months
                    .lock()
                    .unwrap()
                    .get(&key)
                    .is_some_and(|month| !month.bills.is_empty());
                if !(bills.is_empty() && known && !force) {
                    let _ = cache::save_gourmet_billing(self.kv.as_ref(), &key, &bills);
                    let label = cache::month_label(&key);
                    let now = self.clock.now_epoch_ms();
                    self.gourmet_months
                        .lock()
                        .unwrap()
                        .insert(key.clone(), build_gourmet_month(&key, &label, bills, now));
                }
                *self.loading.lock().unwrap() = false;
                Ok(())
            }
            Err(e) => {
                let msg = match e.to_string().as_str() {
                    "" => "Abrechnung konnte nicht geladen werden".to_string(),
                    s => s.to_string(),
                };
                *self.error.lock().unwrap() = Some(msg);
                *self.loading.lock().unwrap() = false;
                Ok(()) // failure is captured in `error`, not propagated (v1 store semantics)
            }
        }
    }

    /// §4.2 Ventopay fetch. Non-blocking: never sets loading/error; silent on failure.
    pub async fn fetch_ventopay_billing(&self, offset: u8, force: bool) -> CoreResult<()> {
        let Some(key) = self.month_key(offset) else {
            return Ok(());
        };
        self.publish_cached(&key);
        if offset > 2 && self.cached_has(&key) {
            return Ok(());
        }
        if offset != 0 && !force {
            if let Some(m) = self.ventopay_months.lock().unwrap().get(&key) {
                if !m.transactions.is_empty() {
                    return Ok(());
                }
            }
        }
        if !self.ventopay.is_authenticated() {
            return Ok(()); // §4.2 step 3
        }
        let (from, to) = month_range(&key);
        match self.ventopay.get_transactions(&from, &to).await {
            Ok(txs) => {
                let known = self
                    .ventopay_months
                    .lock()
                    .unwrap()
                    .get(&key)
                    .is_some_and(|month| !month.transactions.is_empty());
                if !(txs.is_empty() && known && !force) {
                    let _ = cache::save_ventopay_billing(self.kv.as_ref(), &key, &txs);
                    let label = cache::month_label(&key);
                    let now = self.clock.now_epoch_ms();
                    self.ventopay_months
                        .lock()
                        .unwrap()
                        .insert(key.clone(), build_ventopay_month(&key, &label, txs, now));
                }
            }
            Err(_) => { /* non-blocking: swallow (billing §4.2 step 8) */ }
        }
        Ok(())
    }
}

/// Gourmet totals (billing §4.1 step 6).
fn build_gourmet_month(
    key: &str,
    label: &str,
    bills: Vec<Bill>,
    fetched_at: i64,
) -> GourmetMonthlyBilling {
    let mut total_gross = 0.0;
    let mut total_subsidy = 0.0;
    let mut total_discount = 0.0;
    let mut total_billing = 0.0;
    for b in &bills {
        for it in &b.items {
            total_gross += it.total;
            total_subsidy += it.subsidy;
            total_discount += it.discount_value;
        }
        total_billing += b.billing;
    }
    GourmetMonthlyBilling {
        month_key: key.to_string(),
        label: label.to_string(),
        bills,
        total_gross,
        total_subsidy,
        total_discount,
        total_billing,
        fetched_at,
    }
}

/// Ventopay total = Σ amount (billing §4.2 step 5).
fn build_ventopay_month(
    key: &str,
    label: &str,
    transactions: Vec<VentopayTransaction>,
    fetched_at: i64,
) -> VentopayMonthlyBilling {
    let total = transactions.iter().map(|t| t.amount).sum();
    VentopayMonthlyBilling {
        month_key: key.to_string(),
        label: label.to_string(),
        transactions,
        total,
        fetched_at,
    }
}

/// "YYYY-MM" → (first-day-key, last-day-key) as "YYYY-MM-DD" (billing §2.2).
fn month_range(month_key: &str) -> (String, String) {
    let (y, m) = parse_key(month_key);
    let first = format!("{y:04}-{m:02}-01");
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    let last_day = chrono::NaiveDate::from_ymd_opt(ny, nm, 1)
        .and_then(|d| d.pred_opt())
        .map(|d| {
            use chrono::Datelike;
            d.day()
        })
        .unwrap_or(28);
    (first, format!("{y:04}-{m:02}-{last_day:02}"))
}

fn parse_key(key: &str) -> (i32, u32) {
    let mut it = key.split('-');
    let y = it.next().and_then(|s| s.parse().ok()).unwrap_or(1970);
    let m = it.next().and_then(|s| s.parse().ok()).unwrap_or(1);
    (y, m)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datetime::{FixedClock, SystemClock};
    use crate::domain::Credentials;
    use crate::gourmet::api::GourmetApi;
    use crate::http::{CapturingTransport, HttpResponse};
    use crate::storage::MemoryKv;
    use crate::ventopay::api::VentopayApi;
    use crate::ventopay::provider::VentopayProvider;
    use chrono::TimeZone;

    /// Wrap live APIs in providers (the store now takes providers).
    fn gp(api: Arc<GourmetApi>) -> Arc<GourmetProvider> {
        Arc::new(GourmetProvider::new(api, Arc::new(SystemClock)))
    }
    fn vp(api: Arc<VentopayApi>) -> Arc<VentopayProvider> {
        Arc::new(VentopayProvider::new(api, Arc::new(SystemClock)))
    }

    const G_LOGIN_PAGE: &str = include_str!("../../tests/fixtures/gourmet/login-page.html");
    const G_LOGIN_OK: &str = include_str!("../../tests/fixtures/gourmet/login-success.html");

    fn ok(body: &str) -> HttpResponse {
        HttpResponse {
            status: 200,
            headers: vec![],
            body: body.into(),
        }
    }

    fn feb_2026_clock() -> Arc<FixedClock> {
        let ms = chrono::Local
            .with_ymd_and_hms(2026, 2, 10, 12, 0, 0)
            .single()
            .unwrap()
            .timestamp_millis();
        Arc::new(FixedClock { epoch_ms: ms })
    }

    async fn logged_in_gourmet(t: &Arc<CapturingTransport>) -> Arc<GourmetProvider> {
        t.queue_response(ok(G_LOGIN_PAGE));
        t.queue_response(ok(G_LOGIN_OK));
        let api = Arc::new(GourmetApi::new(t.clone()));
        api.login(Credentials {
            username: "u".into(),
            password: "p".into(),
        })
        .await
        .unwrap();
        gp(api)
    }

    /// One step past the cache asks the store — once. While it answers, the
    /// offer keeps extending; a refusal ends it for the session.
    #[tokio::test]
    async fn a_month_past_the_cache_is_probed_once_and_the_offer_ends_on_refusal() {
        let t = Arc::new(CapturingTransport::new());
        let kv = Arc::new(MemoryKv::new());
        let gourmet = logged_in_gourmet(&t).await;
        let store = BillingStore::new(
            gourmet,
            vp(Arc::new(VentopayApi::new(t.clone()))),
            kv.clone(),
            feb_2026_clock(),
        );
        let probe_key = store.month_options()[3].key.clone();
        assert_eq!(probe_key, "2025-11", "one month past the window");

        // getBillings: authenticated probe, then the wrapper payload.
        t.queue_response(ok(G_LOGIN_OK));
        t.queue_response(ok(
            r#"{"Billings":[{"BillNr":1,"BillDate":"2025-11-10T12:00:00","Location":"Wien","Billing":4.5,"BillingItemInfo":[]}]}"#,
        ));
        store.fetch_billing(3, false).await.unwrap();
        let month = store
            .gourmet_month("2025-11")
            .expect("the probed month is published and cached");
        assert_eq!(month.bills.len(), 1);
        assert_eq!(
            store.month_options()[3].key,
            "2025-11",
            "the month now comes from disk"
        );

        // The store refuses the next one: the offer stops, and the option the
        // user was looking at is gone rather than sitting there empty.
        t.queue_response(HttpResponse {
            status: 500,
            headers: vec![],
            body: String::new(),
        });
        store.fetch_billing(4, false).await.unwrap();
        let keys: Vec<String> = store.month_options().into_iter().map(|o| o.key).collect();
        assert_eq!(keys.last().map(String::as_str), Some("2025-11"));
        assert_eq!(store.month_key(4), None, "nothing left to step onto");
    }

    /// Billing months are discovered from disk: the three the store answers
    /// for, then everything older that is still cached. Selecting an older
    /// month reads the disk and never sends a request.
    #[tokio::test]
    async fn cached_history_joins_the_month_options_without_a_request() {
        let t = Arc::new(CapturingTransport::new());
        let kv = Arc::new(MemoryKv::new());
        // Two months from before the window, one Gourmet-only, one Ventopay-only.
        cache::save_gourmet_billing(
            kv.as_ref(),
            "2025-11",
            &[Bill {
                bill_nr: 1,
                bill_date_epoch_ms: 1_762_000_000_000,
                location: "Wien".into(),
                items: Vec::new(),
                billing: 4.5,
            }],
        )
        .unwrap();
        cache::save_ventopay_billing(kv.as_ref(), "2025-10", &[]).unwrap();
        let store = BillingStore::new(
            gp(Arc::new(GourmetApi::new(t.clone()))),
            vp(Arc::new(VentopayApi::new(t.clone()))),
            kv.clone(),
            feb_2026_clock(),
        );
        store.load_cached_months();
        assert!(
            store.gourmet_month("2025-11").is_some(),
            "cached history is in memory right after restore"
        );
        assert!(
            store.ventopay_month("2025-10").is_some(),
            "Ventopay cached history is in memory right after restore"
        );

        let opts = store.month_options();
        let keys: Vec<&str> = opts.iter().map(|o| o.key.as_str()).collect();
        assert_eq!(
            keys,
            ["2026-02", "2026-01", "2025-12", "2025-11", "2025-10", "2025-09"],
            "the window first, then the older months, newest first, then one more to ask about"
        );
        assert_eq!(opts[3].offset, 3, "an offset is the option's position");

        // Selecting month 3 asks nobody: the store has no offset for it.
        store.fetch_billing(3, false).await.unwrap();
        store.fetch_ventopay_billing(3, false).await.unwrap();
        assert!(
            t.requests().is_empty(),
            "history older than the window is read from disk only"
        );
        let month = store
            .gourmet_month("2025-11")
            .expect("published from cache");
        assert_eq!(month.bills.len(), 1);
    }

    #[tokio::test]
    async fn month_options_are_the_window_plus_one_provisional_month() {
        let t = Arc::new(CapturingTransport::new());
        let store = BillingStore::new(
            gp(Arc::new(GourmetApi::new(t.clone()))),
            vp(Arc::new(VentopayApi::new(t.clone()))),
            Arc::new(MemoryKv::new()),
            feb_2026_clock(),
        );
        let opts = store.month_options();
        assert_eq!(
            opts.len(),
            4,
            "three the store answers for, one to ask about"
        );
        assert_eq!(opts[0].key, "2026-02");
        assert_eq!(opts[0].label, "Februar 2026");
        assert_eq!(opts[1].key, "2026-01");
        assert_eq!(opts[2].key, "2025-12");
        assert_eq!(
            opts[3].key, "2025-11",
            "one month further back, offered once"
        );
    }

    #[tokio::test]
    async fn fetch_billing_computes_totals_and_caches() {
        let t = Arc::new(CapturingTransport::new());
        let gourmet = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let store = BillingStore::new(
            gourmet,
            vp(Arc::new(VentopayApi::new(t.clone()))),
            kv.clone(),
            feb_2026_clock(),
        );
        // getBillings: probe GET /start/ (authenticated) + POST wrapper response.
        t.queue_response(ok(G_LOGIN_OK)); // probe
        t.queue_response(ok(
            r#"{"Billings":[{"BillNr":1,"BillDate":"2026-02-10T12:00:00","Location":"Wien","Billing":4.5,"BillingItemInfo":[{"Id":"i","ArticleId":"a","Count":1,"Description":"x","Total":5.5,"Subsidy":2.5,"DiscountValue":0.0,"IsCustomMenu":false}]}]}"#,
        ));
        store.fetch_billing(0, false).await.unwrap();

        let m = store.gourmet_month("2026-02").unwrap();
        assert_eq!(m.bills.len(), 1);
        assert!((m.total_gross - 5.5).abs() < 1e-9);
        assert!((m.total_subsidy - 2.5).abs() < 1e-9);
        assert!((m.total_billing - 4.5).abs() < 1e-9);
        assert!(store.error().is_none());
        // cached
        assert!(cache::load_gourmet_billing(kv.as_ref(), "2026-02").is_some());
    }

    /// A month with bills on disk paints before the request, and a store that
    /// answers empty for it never deletes what it has: swiping one month away
    /// and back used to leave the month blank.
    #[tokio::test]
    async fn a_cached_month_survives_an_empty_answer() {
        let t = Arc::new(CapturingTransport::new());
        let gourmet = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let store = BillingStore::new(
            gourmet,
            vp(Arc::new(VentopayApi::new(t.clone()))),
            kv.clone(),
            feb_2026_clock(),
        );
        // A month already on disk, from a previous run.
        let cached = vec![Bill {
            bill_nr: 7,
            bill_date_epoch_ms: 1_770_000_000_000,
            location: "Wien".into(),
            items: Vec::new(),
            billing: 4.5,
        }];
        cache::save_gourmet_billing(kv.as_ref(), "2026-02", &cached).unwrap();

        // The store answers with no bills this time.
        t.queue_response(ok(G_LOGIN_OK)); // probe
        t.queue_response(ok(r#"{"Billings":[]}"#));
        store.fetch_billing(0, false).await.unwrap();

        let month = store
            .gourmet_month("2026-02")
            .expect("the cached month is still there");
        assert_eq!(month.bills.len(), 1, "an empty answer is not a deletion");
        assert!(cache::load_gourmet_billing(kv.as_ref(), "2026-02").is_some());
    }

    #[tokio::test]
    async fn ventopay_fetch_skipped_when_not_authenticated() {
        let t = Arc::new(CapturingTransport::new());
        let store = BillingStore::new(
            gp(Arc::new(GourmetApi::new(t.clone()))),
            vp(Arc::new(VentopayApi::new(t.clone()))), // never logged in
            Arc::new(MemoryKv::new()),
            feb_2026_clock(),
        );
        store.fetch_ventopay_billing(0, false).await.unwrap();
        assert!(store.ventopay_month("2026-02").is_none());
        assert_eq!(t.requests().len(), 0); // nothing sent
    }

    #[tokio::test]
    async fn past_month_with_data_is_not_refetched() {
        let t = Arc::new(CapturingTransport::new());
        let gourmet = logged_in_gourmet(&t).await;
        let store = BillingStore::new(
            gourmet,
            vp(Arc::new(VentopayApi::new(t.clone()))),
            Arc::new(MemoryKv::new()),
            feb_2026_clock(),
        );
        // seed offset-1 (2026-01) with a non-empty entry
        t.queue_response(ok(G_LOGIN_OK)); // probe
        t.queue_response(ok(
            r#"{"Billings":[{"BillNr":1,"BillDate":"2026-01-10T12:00:00","Location":"W","Billing":1.0,"BillingItemInfo":[]}]}"#,
        ));
        store.fetch_billing(1, false).await.unwrap();
        let count_after_first = t.requests().len();
        // second fetch of the same past month must NOT hit the network again.
        store.fetch_billing(1, false).await.unwrap();
        assert_eq!(t.requests().len(), count_after_first);
    }
}
