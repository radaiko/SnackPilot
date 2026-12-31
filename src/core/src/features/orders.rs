//! Orders feature service (03-features/orders.md §8). Fetch/confirm/cancel orchestration,
//! upcoming/past split at device-local midnight, cache write-through.
//!
//! The post-fetch notification hooks (daily reminder / cancel reminder) run inside
//! `fetch_orders` after a successful fetch (Phase 1e; notifications-daily-reminder §2 trigger 2,
//! notifications-location §5 retraction path 2) and are returned as commands for the shell to
//! deliver — errors there never affect orders state.
use crate::datetime::{is_ordering_cutoff, local_date_key, vienna_date_key, Clock};
use crate::domain::{OrderedMenu, OrdersSplit};
use crate::error::CoreResult;
use crate::features::menus::ORDERING_CUTOFF_MESSAGE;
use crate::features::AnalyticsSink;
use crate::gourmet::provider::GourmetProvider;
use crate::notify::cancel_reminder::check_cancel_reminder;
use crate::notify::daily_reminder::check_daily_reminder;
use crate::notify::{NotificationCommand, GEOFENCE_REMINDER_ID};
use crate::storage::{cache, Kv};
use chrono::{Local, TimeZone};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Non-Error cancellation failure fallback (orders.md §6.2/§8).
const CANCEL_FAILED_MESSAGE: &str = "Bestellung konnte nicht storniert werden";

pub struct OrderStore {
    gourmet: Arc<GourmetProvider>,
    kv: Arc<dyn Kv>,
    clock: Arc<dyn Clock>,
    orders: Mutex<Vec<OrderedMenu>>,
    loading: Mutex<bool>,
    cancelling_id: Mutex<Option<String>>,
    error: Mutex<Option<String>>,
    analytics: Option<Arc<dyn AnalyticsSink>>,
}

impl OrderStore {
    pub fn new(gourmet: Arc<GourmetProvider>, kv: Arc<dyn Kv>, clock: Arc<dyn Clock>) -> Self {
        Self {
            gourmet,
            kv,
            clock,
            orders: Mutex::new(Vec::new()),
            loading: Mutex::new(false),
            cancelling_id: Mutex::new(None),
            error: Mutex::new(None),
            analytics: None,
        }
    }

    /// Attach the analytics sink (`order.cancelled` is emitted from the cancel paths).
    pub fn with_analytics(mut self, analytics: Arc<dyn AnalyticsSink>) -> Self {
        self.analytics = Some(analytics);
        self
    }

    /// Fire-and-forget `order.cancelled` with the number of positions cancelled (§6.1/§6.2).
    fn emit_cancelled(&self, count: usize) {
        if let Some(a) = &self.analytics {
            a.track(
                "order.cancelled".to_string(),
                HashMap::from([("count".to_string(), count.to_string())]),
            );
        }
    }

    pub fn orders(&self) -> Vec<OrderedMenu> {
        self.orders.lock().unwrap().clone()
    }
    pub fn error(&self) -> Option<String> {
        self.error.lock().unwrap().clone()
    }
    pub fn cancelling_id(&self) -> Option<String> {
        self.cancelling_id.lock().unwrap().clone()
    }

    /// Load `orders_list` from cache into memory; absent/corrupt → no change (caching §3.4).
    pub fn load_cached_orders(&self) {
        if let Some(orders) = cache::load_orders(self.kv.as_ref()) {
            *self.orders.lock().unwrap() = orders;
        }
    }

    /// §8 — always a network fetch; in-flight guard; cache write-through; on failure keep
    /// existing orders and set `error`. After a **successful** fetch, re-run the notification
    /// checks (notifications-daily-reminder §2 trigger 2: `fetchOrders` → `checkDailyReminder`;
    /// notifications-location §5 retraction path 2) and return the commands for the shell to
    /// deliver. All errors are swallowed — a notification failure never affects orders/error.
    pub async fn fetch_orders(&self) -> CoreResult<Vec<NotificationCommand>> {
        if *self.loading.lock().unwrap() {
            return Ok(vec![]); // in-flight guard
        }
        *self.loading.lock().unwrap() = true;
        match self.gourmet.get_orders().await {
            Ok(orders) => {
                *self.orders.lock().unwrap() = orders.clone();
                *self.loading.lock().unwrap() = false;
                let _ = cache::save_orders(self.kv.as_ref(), &orders);
                // Phase 1e hooks, in one swallow-all block: they must not affect orders/error.
                Ok(self.post_fetch_notifications(&orders))
            }
            Err(e) => {
                *self.error.lock().unwrap() = Some(e.user_message());
                *self.loading.lock().unwrap() = false;
                Ok(vec![]) // failure captured in `error`; existing orders kept
            }
        }
    }

    /// The post-fetch notification decisions: retract the geofence "no order" notice when an
    /// order exists for Vienna-today (notifications-location §5 retraction path 2), then the
    /// two order-driven reminders. Settings come from the core KV so background callers need
    /// no shell state.
    fn post_fetch_notifications(&self, orders: &[OrderedMenu]) -> Vec<NotificationCommand> {
        let mut commands = Vec::new();
        let today = vienna_date_key(self.clock.now_epoch_ms());
        if orders
            .iter()
            .any(|o| local_date_key(o.date_epoch_ms) == today)
        {
            commands.push(NotificationCommand::CancelPending {
                id: GEOFENCE_REMINDER_ID.to_string(),
            });
        }
        commands.extend(self.order_reminder_commands(orders));
        commands
    }

    /// The single implementation of the two order-driven reminder checks (daily first, then
    /// cancel), from the KV-backed settings and the persisted at-company flag. Shared by the
    /// post-fetch path and the headless order-sync check (REQ-NTF-03).
    fn order_reminder_commands(&self, orders: &[OrderedMenu]) -> Vec<NotificationCommand> {
        let settings = cache::load_daily_reminder_settings(self.kv.as_ref());
        let at_company = cache::load_is_at_company(self.kv.as_ref());
        let has_location = cache::load_company_location(self.kv.as_ref()).is_some();
        let mut commands = Vec::new();
        if let Some(c) = check_daily_reminder(self.clock.as_ref(), &settings, orders) {
            commands.push(c);
        }
        if let Some(c) =
            check_cancel_reminder(self.clock.as_ref(), at_company, has_location, orders)
        {
            commands.push(c);
        }
        commands
    }

    /// Headless order-sync check (§4.4): evaluate both order-driven reminders against the
    /// CURRENT cached/in-memory orders without any network call and without the geofence
    /// retract (that belongs to the fetch path only). This is what the iOS
    /// BGTaskScheduler handler and the Android WorkManager worker run in the background —
    /// it needs no shell state because the daily-reminder settings live in the core KV.
    /// Loads the cache first so a freshly-started background process sees real orders.
    pub fn run_order_sync_check(&self) -> Vec<NotificationCommand> {
        self.load_cached_orders();
        self.order_reminder_commands(&self.orders())
    }

    /// §5.3 — confirm: clear error, call the API confirm, re-fetch.
    pub async fn confirm_orders(&self) -> CoreResult<()> {
        *self.error.lock().unwrap() = None;
        if let Err(e) = self.gourmet.confirm_orders().await {
            *self.error.lock().unwrap() = Some(e.user_message());
            return Ok(());
        }
        self.fetch_orders().await?;
        Ok(())
    }

    /// Split requested positions into cancellable targets (id + local calendar date key),
    /// cutoff-blocked IDs, and IDs missing from the loaded order list. Order dates are parsed
    /// as device-local midnight, so recover their calendar day via local date, not Vienna.
    /// Missing IDs cannot have their date checked, so they fail closed without claiming a cutoff.
    fn filter_cancellations(
        &self,
        position_ids: Vec<String>,
    ) -> (Vec<(String, String)>, bool, bool) {
        let orders = self.orders.lock().unwrap();
        let mut eligible = Vec::new();
        let mut blocked = false;
        let mut unknown = false;
        for position_id in position_ids {
            match orders.iter().find(|o| o.position_id == position_id) {
                Some(order) => {
                    let date_key = local_date_key(order.date_epoch_ms);
                    if is_ordering_cutoff(self.clock.as_ref(), &date_key) {
                        blocked = true;
                    } else {
                        eligible.push((position_id, date_key));
                    }
                }
                None => unknown = true,
            }
        }
        (eligible, blocked, unknown)
    }

    /// §6.2 — cancel one position: mark cancelling, call the API, re-fetch, clear marker.
    pub async fn cancel_order(&self, position_id: String) -> CoreResult<()> {
        *self.cancelling_id.lock().unwrap() = Some(position_id.clone());
        *self.error.lock().unwrap() = None;
        let (targets, mut blocked, unknown) = self.filter_cancellations(vec![position_id]);
        if targets.is_empty() {
            *self.cancelling_id.lock().unwrap() = None;
            *self.error.lock().unwrap() = Some(if blocked {
                ORDERING_CUTOFF_MESSAGE.to_string()
            } else {
                CANCEL_FAILED_MESSAGE.to_string()
            });
            return Ok(());
        }
        let outcome = self.gourmet.cancel_orders(targets).await;
        *self.cancelling_id.lock().unwrap() = None;
        blocked |= !outcome.blocked.is_empty();
        let count = outcome.cancelled.len();
        if count > 0 {
            self.emit_cancelled(count);
            self.fetch_orders().await?;
        }
        let cancellation_error = if let Some(e) = outcome.error {
            Some(e.user_message())
        } else if blocked {
            Some(ORDERING_CUTOFF_MESSAGE.to_string())
        } else if unknown {
            Some(CANCEL_FAILED_MESSAGE.to_string())
        } else {
            None
        };
        if cancellation_error.is_some() {
            *self.error.lock().unwrap() = cancellation_error;
        }
        Ok(())
    }

    /// §6.1 batch — cancel several positions in ONE edit-mode session (the "week of holiday" case).
    /// Far cheaper + safer than N single cancels (one enter/exit, not N). No-op on an empty list.
    /// Cutoff-blocked positions are filtered individually; eligible positions still submit.
    pub async fn cancel_orders(&self, position_ids: Vec<String>) -> CoreResult<()> {
        if position_ids.is_empty() {
            return Ok(());
        }
        *self.error.lock().unwrap() = None;
        let (targets, mut blocked, unknown) = self.filter_cancellations(position_ids);
        if targets.is_empty() {
            *self.error.lock().unwrap() = if blocked {
                Some(ORDERING_CUTOFF_MESSAGE.to_string())
            } else if unknown {
                Some(CANCEL_FAILED_MESSAGE.to_string())
            } else {
                None
            };
            return Ok(());
        }
        let outcome = self.gourmet.cancel_orders(targets).await;
        blocked |= !outcome.blocked.is_empty();
        let count = outcome.cancelled.len();
        if count > 0 {
            self.emit_cancelled(count);
            self.fetch_orders().await?;
        }
        let cancellation_error = if let Some(e) = outcome.error {
            Some(e.user_message())
        } else if blocked {
            Some(ORDERING_CUTOFF_MESSAGE.to_string())
        } else if unknown {
            Some(CANCEL_FAILED_MESSAGE.to_string())
        } else {
            None
        };
        if cancellation_error.is_some() {
            *self.error.lock().unwrap() = cancellation_error;
        }
        Ok(())
    }

    /// §7 — upcoming (`date >= today`) / past (`date < today`) at device-local midnight.
    pub fn split(&self) -> OrdersSplit {
        let midnight = local_midnight_ms(self.clock.now_epoch_ms());
        let orders = self.orders.lock().unwrap();
        let (upcoming, past): (Vec<_>, Vec<_>) = orders
            .iter()
            .cloned()
            .partition(|o| o.date_epoch_ms >= midnight);
        OrdersSplit { upcoming, past }
    }
}

/// Device-local start-of-today epoch ms.
fn local_midnight_ms(now_epoch_ms: i64) -> i64 {
    let dt = Local
        .timestamp_millis_opt(now_epoch_ms)
        .single()
        .expect("valid epoch");
    let midnight = dt.date_naive().and_hms_opt(0, 0, 0).unwrap();
    Local
        .from_local_datetime(&midnight)
        .single()
        .expect("valid local midnight")
        .timestamp_millis()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::datetime::{FixedClock, SystemClock};
    use crate::domain::Credentials;
    use crate::features::AnalyticsSink;
    use crate::gourmet::api::GourmetApi;
    use crate::http::{CapturingTransport, HttpResponse, RequestBody};
    use crate::notify::{CANCEL_REMINDER_ID, DAILY_REMINDER_ID, GEOFENCE_REMINDER_ID};
    use crate::storage::MemoryKv;
    use std::sync::Mutex as StdMutex;

    fn vienna_ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
        chrono_tz::Europe::Vienna
            .with_ymd_and_hms(y, mo, d, h, mi, 0)
            .single()
            .unwrap()
            .timestamp_millis()
    }

    fn local_ms(y: i32, mo: u32, d: u32, h: u32, mi: u32) -> i64 {
        Local
            .with_ymd_and_hms(y, mo, d, h, mi, 0)
            .single()
            .unwrap()
            .timestamp_millis()
    }

    /// A 2026-02-10 host-local instant whose Vienna date differs when host tz != Vienna.
    fn local_day_with_vienna_mismatch() -> i64 {
        [local_ms(2026, 2, 10, 23, 59), local_ms(2026, 2, 10, 0, 1)]
            .into_iter()
            .find(|&ms| vienna_date_key(ms) != "2026-02-10")
            .unwrap_or_else(|| local_ms(2026, 2, 10, 12, 0))
    }

    /// Wrap a live GourmetApi in a provider (stores now take `Arc<GourmetProvider>`).
    fn gp(api: Arc<GourmetApi>) -> Arc<GourmetProvider> {
        Arc::new(GourmetProvider::new(api, Arc::new(SystemClock)))
    }

    const G_LOGIN_PAGE: &str = include_str!("../../tests/fixtures/gourmet/login-page.html");
    const G_LOGIN_OK: &str = include_str!("../../tests/fixtures/gourmet/login-success.html");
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

    async fn logged_in_gourmet(t: &Arc<CapturingTransport>) -> Arc<GourmetProvider> {
        t.queue_response(ok(G_LOGIN_PAGE));
        t.queue_response(ok(G_LOGIN_OK));
        let api = Arc::new(GourmetApi::with_clock(
            t.clone(),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
            }),
        ));
        api.login(Credentials {
            username: "u".into(),
            password: "p".into(),
        })
        .await
        .unwrap();
        gp(api)
    }

    #[tokio::test]
    async fn fetch_orders_parses_and_caches() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let store = OrderStore::new(g, kv.clone(), Arc::new(SystemClock));
        t.queue_response(ok(ORDERS_PAGE));
        store.fetch_orders().await.unwrap();
        assert!(!store.orders().is_empty());
        assert!(store.error().is_none());
        assert!(cache::load_orders(kv.as_ref()).is_some());
    }

    #[tokio::test]
    async fn fetch_failure_keeps_orders_and_sets_error() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        // seed cached orders
        let seeded = vec![OrderedMenu {
            position_id: "P1".into(),
            eating_cycle_id: String::new(),
            date_epoch_ms: 0,
            title: "MENÜ I".into(),
            subtitle: String::new(),
            approved: true,
        }];
        cache::save_orders(kv.as_ref(), &seeded).unwrap();
        let store = OrderStore::new(g, kv.clone(), Arc::new(SystemClock));
        store.load_cached_orders();
        assert_eq!(store.orders().len(), 1);
        // no queued response → the GET errors → error set, orders kept.
        store.fetch_orders().await.unwrap();
        assert!(store.error().is_some());
        assert_eq!(store.orders().len(), 1);
    }

    // @req REQ-NTF-02 (post-fetch commands) and REQ-NTF-03 (headless half below)
    /// Phase 1e wiring: a successful fetch runs the post-fetch hooks (spec
    /// notifications-daily-reminder §2 step 2 / cancel-reminder §2 step 1) and hands the
    /// commands back to the caller. Clock fixed at 08:00 Vienna on 2026-02-10, reminder
    /// at 11:00 → before target with an order today → ScheduleAt for the daily id; the
    /// cancel hook is not at company with an order today before its 08:45 target →
    /// ScheduleAt for the cancel id too. The headless run_order_sync_check reads the same
    /// cache without any network call.
    #[tokio::test]
    async fn fetch_emits_post_fetch_notification_commands() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let clock = Arc::new(FixedClock {
            epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
        });
        cache::set_daily_reminder_enabled(kv.as_ref(), true);
        cache::set_daily_reminder_time(kv.as_ref(), 11, 0);
        cache::save_company_location(
            kv.as_ref(),
            &crate::domain::CompanyLocation {
                latitude: 48.2,
                longitude: 16.37,
            },
        )
        .unwrap();
        let store = OrderStore::new(g, kv.clone(), clock);
        t.queue_response(ok(ORDERS_PAGE));
        let cmds = store.fetch_orders().await.unwrap();
        assert!(store.error().is_none());
        assert!(cmds.iter().any(|c| matches!(
            c,
            NotificationCommand::ScheduleAt { id, .. } if id == DAILY_REMINDER_ID
        )));
        assert!(cmds.iter().any(|c| matches!(
            c,
            NotificationCommand::ScheduleAt { id, .. } if id == CANCEL_REMINDER_ID
        )));

        // Headless check: same commands from the cache alone, no further network calls
        // (the transport has nothing queued — a request would error, and `error` stays clear).
        let again = store.run_order_sync_check();
        assert!(again.iter().any(|c| matches!(
            c,
            NotificationCommand::ScheduleAt { id, .. } if id == DAILY_REMINDER_ID
        )));
        assert!(store.error().is_none());
    }

    // @req REQ-NTF-02
    #[tokio::test]
    async fn fetch_without_company_location_does_not_schedule_the_cancel_reminder() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let clock = Arc::new(FixedClock {
            epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
        });
        let store = OrderStore::new(g, kv, clock);
        t.queue_response(ok(ORDERS_PAGE));
        let cmds = store.fetch_orders().await.unwrap();
        assert!(
            !cmds.iter().any(|c| matches!(
                c,
                NotificationCommand::ScheduleAt { id, .. } | NotificationCommand::FireNow { id, .. }
                    if id == CANCEL_REMINDER_ID
            )),
            "got {cmds:?}"
        );
        assert!(
            cmds.iter().any(|c| matches!(
                c,
                NotificationCommand::CancelPending { id } if id == CANCEL_REMINDER_ID
            )),
            "the pending cancel reminder must be retracted, got {cmds:?}"
        );
    }

    // @req REQ-NTF-02
    #[tokio::test]
    async fn fetch_on_failure_emits_no_commands() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let clock = Arc::new(FixedClock {
            epoch_ms: vienna_ms(2026, 2, 10, 11, 30),
        });
        cache::set_daily_reminder_enabled(kv.as_ref(), true);
        cache::set_daily_reminder_time(kv.as_ref(), 11, 0);
        let store = OrderStore::new(g, kv.clone(), clock);
        // no queued response → fetch fails → hooks must NOT run (spec: only after success)
        let cmds = store.fetch_orders().await.unwrap();
        assert!(cmds.is_empty());
        assert!(store.error().is_some());
    }

    /// True when no command in `cmds` carries the geofence notification id.
    fn no_geofence_command(cmds: &[NotificationCommand]) -> bool {
        !cmds.iter().any(|c| {
            let id = match c {
                NotificationCommand::ScheduleAt { id, .. }
                | NotificationCommand::FireNow { id, .. }
                | NotificationCommand::CancelPending { id } => id,
            };
            id == GEOFENCE_REMINDER_ID
        })
    }

    /// REQ-NTF-02: a fetch whose orders include one for Vienna-today retracts the pending
    /// geofence "no order" notice FIRST, then the daily-reminder, then the cancel-reminder
    /// command (orders.md §8, notifications-location §5 retraction path 2).
    // @req REQ-NTF-02
    #[tokio::test]
    async fn fetch_cancels_geofence_notice_when_order_today() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let clock = Arc::new(FixedClock {
            epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
        });
        cache::set_daily_reminder_enabled(kv.as_ref(), true);
        cache::set_daily_reminder_time(kv.as_ref(), 11, 0);
        cache::save_company_location(
            kv.as_ref(),
            &crate::domain::CompanyLocation {
                latitude: 48.2,
                longitude: 16.37,
            },
        )
        .unwrap();
        let store = OrderStore::new(g, kv.clone(), clock);
        // ORDERS_PAGE holds an order for 10.02.2026 → today at this clock.
        t.queue_response(ok(ORDERS_PAGE));
        let cmds = store.fetch_orders().await.unwrap();
        assert!(
            matches!(&cmds[0], NotificationCommand::CancelPending { id } if id == GEOFENCE_REMINDER_ID),
            "geofence cancel must come first, got {cmds:?}"
        );
        assert!(
            matches!(&cmds[1], NotificationCommand::ScheduleAt { id, .. } if id == DAILY_REMINDER_ID),
            "daily reminder must follow the geofence cancel, got {cmds:?}"
        );
        assert!(
            matches!(&cmds[2], NotificationCommand::ScheduleAt { id, .. } if id == CANCEL_REMINDER_ID),
            "cancel reminder must come last, got {cmds:?}"
        );
    }

    /// REQ-NTF-02: the geofence retract compares the order's local calendar day against
    /// Vienna-today. Pick a host-local 10.02 instant that lands on another Vienna day
    /// whenever the host zone differs from Vienna (they coincide on a Vienna host).
    // @req REQ-NTF-02
    #[tokio::test]
    async fn post_fetch_geofence_retract_uses_order_local_calendar_date() {
        let t = Arc::new(CapturingTransport::new());
        let g = gp(Arc::new(GourmetApi::new(t.clone())));
        let store = OrderStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
            }),
        );
        let order_ms = local_day_with_vienna_mismatch();
        assert_eq!(local_date_key(order_ms), "2026-02-10");

        let cmds = store.post_fetch_notifications(&[order("POS-001", order_ms)]);

        assert!(
            cmds.iter().any(|c| matches!(
                c,
                NotificationCommand::CancelPending { id } if id == GEOFENCE_REMINDER_ID
            )),
            "expected local-today order to retract geofence notice, got {cmds:?}"
        );
    }

    /// REQ-NTF-02: with no order for Vienna-today the fetch must NOT retract the geofence
    /// notice. Clock on 2026-02-09: ORDERS_PAGE holds orders only for 10.–12.02.2026.
    // @req REQ-NTF-02
    #[tokio::test]
    async fn fetch_without_order_today_emits_no_geofence_cancel() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let kv = Arc::new(MemoryKv::new());
        let clock = Arc::new(FixedClock {
            epoch_ms: vienna_ms(2026, 2, 9, 8, 0),
        });
        cache::set_daily_reminder_enabled(kv.as_ref(), true);
        cache::set_daily_reminder_time(kv.as_ref(), 11, 0);
        let store = OrderStore::new(g, kv.clone(), clock);
        t.queue_response(ok(ORDERS_PAGE));
        let cmds = store.fetch_orders().await.unwrap();
        assert!(store.error().is_none());
        assert!(no_geofence_command(&cmds), "got {cmds:?}");
    }

    /// REQ-NTF-03: headless check on an empty cache, user not at company → the ONLY command
    /// retracts the pending cancel reminder (notifications-cancel-reminder §3).
    // @req REQ-NTF-03
    #[tokio::test]
    async fn run_order_sync_check_empty_cache_retracts_cancel_reminder() {
        let t = Arc::new(CapturingTransport::new());
        let g = gp(Arc::new(GourmetApi::new(t.clone())));
        let kv = Arc::new(MemoryKv::new());
        let clock = Arc::new(FixedClock {
            epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
        });
        let store = OrderStore::new(g, kv, clock);
        let cmds = store.run_order_sync_check();
        assert_eq!(cmds.len(), 1, "got {cmds:?}");
        assert!(
            matches!(&cmds[0], NotificationCommand::CancelPending { id } if id == CANCEL_REMINDER_ID),
            "got {cmds:?}"
        );
        // no network: the transport never received a request
        assert!(t.requests().is_empty());
    }

    /// REQ-NTF-03: the headless check never carries a geofence command, even when the cache
    /// holds an order for today (the geofence retract belongs to the fetch path only).
    // @req REQ-NTF-03
    #[tokio::test]
    async fn run_order_sync_check_excludes_geofence_cancel() {
        let t = Arc::new(CapturingTransport::new());
        let g = gp(Arc::new(GourmetApi::new(t.clone())));
        let kv = Arc::new(MemoryKv::new());
        let clock = Arc::new(FixedClock {
            epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
        });
        cache::set_daily_reminder_enabled(kv.as_ref(), true);
        cache::set_daily_reminder_time(kv.as_ref(), 11, 0);
        cache::save_orders(
            kv.as_ref(),
            &[OrderedMenu {
                position_id: "P1".into(),
                eating_cycle_id: String::new(),
                date_epoch_ms: vienna_ms(2026, 2, 10, 12, 0),
                title: "MENÜ I".into(),
                subtitle: String::new(),
                approved: false,
            }],
        )
        .unwrap();
        let store = OrderStore::new(g, kv, clock);
        let cmds = store.run_order_sync_check();
        assert!(no_geofence_command(&cmds), "got {cmds:?}");
        assert!(t.requests().is_empty());
    }

    #[tokio::test]
    async fn split_upcoming_and_past_at_local_midnight() {
        let t = Arc::new(CapturingTransport::new());
        let g = gp(Arc::new(GourmetApi::new(t.clone())));
        // fix clock to 2026-02-10 12:00 local
        let midnight = local_midnight_ms(
            chrono::Local
                .with_ymd_and_hms(2026, 2, 10, 12, 0, 0)
                .single()
                .unwrap()
                .timestamp_millis(),
        );
        let clock = Arc::new(FixedClock {
            epoch_ms: midnight + 12 * 3_600_000,
        });
        let store = OrderStore::new(g, Arc::new(MemoryKv::new()), clock);
        *store.orders.lock().unwrap() = vec![
            OrderedMenu {
                position_id: "future".into(),
                eating_cycle_id: String::new(),
                date_epoch_ms: midnight + 24 * 3_600_000, // tomorrow
                title: "x".into(),
                subtitle: String::new(),
                approved: false,
            },
            OrderedMenu {
                position_id: "yesterday".into(),
                eating_cycle_id: String::new(),
                date_epoch_ms: midnight - 3_600_000, // before today
                title: "y".into(),
                subtitle: String::new(),
                approved: true,
            },
            OrderedMenu {
                position_id: "today".into(),
                eating_cycle_id: String::new(),
                date_epoch_ms: midnight, // exactly today → upcoming
                title: "z".into(),
                subtitle: String::new(),
                approved: false,
            },
        ];
        let split = store.split();
        let up: Vec<_> = split
            .upcoming
            .iter()
            .map(|o| o.position_id.as_str())
            .collect();
        let past: Vec<_> = split.past.iter().map(|o| o.position_id.as_str()).collect();
        assert!(up.contains(&"future") && up.contains(&"today"));
        assert_eq!(past, ["yesterday"]);
    }

    #[derive(Default)]
    struct RecordingAnalytics {
        events: StdMutex<Vec<(String, HashMap<String, String>)>>,
    }

    impl AnalyticsSink for RecordingAnalytics {
        fn track(&self, event: String, props: HashMap<String, String>) {
            self.events.lock().unwrap().push((event, props));
        }
    }

    fn order(id: &str, date_epoch_ms: i64) -> OrderedMenu {
        OrderedMenu {
            position_id: id.into(),
            eating_cycle_id: String::new(),
            date_epoch_ms,
            title: "MENÜ I".into(),
            subtitle: String::new(),
            approved: true,
        }
    }

    fn cancelled_counts(analytics: &RecordingAnalytics) -> Vec<String> {
        analytics
            .events
            .lock()
            .unwrap()
            .iter()
            .filter(|(event, _)| event == "order.cancelled")
            .map(|(_, props)| props["count"].clone())
            .collect()
    }

    /// @req REQ-SCR-02
    /// Order dates are parsed as device-local midnight, so the cutoff must key off the
    /// order's local calendar day. At 09:30 Vienna the order for local-today is
    /// cutoff-blocked and must not be sent.
    #[tokio::test]
    async fn cancel_cutoff_uses_order_local_calendar_date() {
        let order_ms = local_day_with_vienna_mismatch();
        assert_eq!(local_date_key(order_ms), "2026-02-10");

        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let before = t.requests().len();
        let store = OrderStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 9, 30),
            }),
        );
        *store.orders.lock().unwrap() = vec![order("POS-001", order_ms)];

        store.cancel_order("POS-001".into()).await.unwrap();

        assert_eq!(
            t.requests().len(),
            before,
            "cutoff-blocked local-today order must not hit transport"
        );
        assert_eq!(store.error().as_deref(), Some(ORDERING_CUTOFF_MESSAGE));
    }

    /// @req REQ-SCR-02
    #[tokio::test]
    async fn single_cancel_at_cutoff_makes_no_request_and_reports_cutoff() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let before = t.requests().len();
        let analytics = Arc::new(RecordingAnalytics::default());
        let store = OrderStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 9, 0),
            }),
        )
        .with_analytics(analytics.clone());
        *store.orders.lock().unwrap() = vec![order("POS-001", vienna_ms(2026, 2, 10, 12, 0))];

        store.cancel_order("POS-001".into()).await.unwrap();

        assert_eq!(
            t.requests().len(),
            before,
            "blocked cancel must not hit transport"
        );
        assert_eq!(store.error().as_deref(), Some(ORDERING_CUTOFF_MESSAGE));
        assert!(cancelled_counts(&analytics).is_empty());
        assert!(store.cancelling_id().is_none());
    }

    /// @req REQ-SCR-02
    #[tokio::test]
    async fn successful_cancel_followed_by_failed_refresh_keeps_error() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let store = OrderStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
            }),
        );
        *store.orders.lock().unwrap() = vec![order("POS-001", vienna_ms(2026, 2, 10, 8, 0))];
        t.queue_response(ok(ORDERS_EDIT));
        t.queue_response(ok(""));
        store.cancel_order("POS-001".into()).await.unwrap();
        assert!(
            store.error().is_some(),
            "refresh failure must remain visible"
        );
    }

    /// @req REQ-SCR-02
    #[tokio::test]
    async fn single_cancel_before_0900_is_sent() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let analytics = Arc::new(RecordingAnalytics::default());
        let store = OrderStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 8, 59),
            }),
        )
        .with_analytics(analytics.clone());
        *store.orders.lock().unwrap() = vec![order("POS-001", vienna_ms(2026, 2, 10, 12, 0))];
        t.queue_response(ok(ORDERS_EDIT)); // cancel form
        t.queue_response(ok("<html>cancelled</html>")); // cancel POST
        t.queue_response(ok(ORDERS_PAGE)); // re-fetch

        store.cancel_order("POS-001".into()).await.unwrap();

        assert!(store.error().is_none(), "{:?}", store.error());
        assert_eq!(cancelled_counts(&analytics), ["1"]);
        assert!(t
            .requests()
            .iter()
            .any(|r| r.url == crate::gourmet::GOURMET_CANCEL_POSITION_URL));
    }

    /// @req REQ-SCR-02
    #[tokio::test]
    async fn single_cancel_with_unknown_position_is_blocked() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let before = t.requests().len();
        let store = OrderStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 8, 0),
            }),
        );
        store.cancel_order("missing".into()).await.unwrap();
        assert_eq!(t.requests().len(), before);
        assert_eq!(
            store.error().as_deref(),
            Some("Bestellung konnte nicht storniert werden")
        );
    }

    /// @req REQ-SCR-02
    #[tokio::test]
    async fn mixed_batch_cancel_submits_future_only_and_keeps_cutoff_error() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let analytics = Arc::new(RecordingAnalytics::default());
        let store = OrderStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 9, 0),
            }),
        )
        .with_analytics(analytics.clone());
        *store.orders.lock().unwrap() = vec![
            order("POS-001", vienna_ms(2026, 2, 10, 12, 0)), // today, blocked
            order("POS-002", vienna_ms(2026, 2, 11, 12, 0)), // future, open
        ];
        t.queue_response(ok(ORDERS_EDIT)); // cancel form lookup
        t.queue_response(ok("<html>cancelled</html>")); // POS-002 cancel POST
        t.queue_response(ok(ORDERS_PAGE)); // re-fetch

        store
            .cancel_orders(vec!["POS-001".into(), "POS-002".into()])
            .await
            .unwrap();

        let cancel_posts: Vec<_> = t
            .requests()
            .into_iter()
            .filter(|r| r.url == crate::gourmet::GOURMET_CANCEL_POSITION_URL)
            .collect();
        assert_eq!(
            cancel_posts.len(),
            1,
            "only the future position is submitted"
        );
        match &cancel_posts[0].body {
            Some(RequestBody::Form(fields)) => assert_eq!(fields[0].1, "POS-002"),
            other => panic!("expected form body, got {other:?}"),
        }
        assert_eq!(cancelled_counts(&analytics), ["1"]);
        assert_eq!(store.error().as_deref(), Some(ORDERING_CUTOFF_MESSAGE));
    }

    /// @req REQ-SCR-02
    #[tokio::test]
    async fn batch_cancel_all_blocked_sends_nothing() {
        let t = Arc::new(CapturingTransport::new());
        let g = logged_in_gourmet(&t).await;
        let before = t.requests().len();
        let analytics = Arc::new(RecordingAnalytics::default());
        let store = OrderStore::new(
            g,
            Arc::new(MemoryKv::new()),
            Arc::new(FixedClock {
                epoch_ms: vienna_ms(2026, 2, 10, 9, 0),
            }),
        )
        .with_analytics(analytics.clone());
        *store.orders.lock().unwrap() = vec![order("POS-001", vienna_ms(2026, 2, 10, 12, 0))];

        store.cancel_orders(vec!["POS-001".into()]).await.unwrap();

        assert_eq!(t.requests().len(), before);
        assert_eq!(store.error().as_deref(), Some(ORDERING_CUTOFF_MESSAGE));
        assert!(cancelled_counts(&analytics).is_empty());
    }
}
