package dev.radaiko.gourmetclient.cmp.ui

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.ExperimentalTestApi
import androidx.compose.ui.test.assertIsNotEnabled
import androidx.compose.ui.test.assertTextEquals
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.compose.ui.test.performScrollTo
import androidx.compose.ui.test.runComposeUiTest
import dev.radaiko.gourmetclient.cmp.model.Alert
import dev.radaiko.gourmetclient.cmp.model.NotificationsView
import dev.radaiko.gourmetclient.cmp.model.ReminderChip
import kotlin.test.Test
import kotlin.test.assertEquals

/**
 * Benachrichtigungen (`04-ui-ux.md` §3.8): the reminder switch and its twelve chips, the two
 * location states, the log's three states and the model's alert.
 */
@OptIn(ExperimentalTestApi::class)
class NotificationsScreenTest {
    private val chips = buildList {
        for (hour in 11..13) for (minute in listOf(0, 15, 30, 45)) {
            add(
                ReminderChip(
                    label = "${hour.toString().padStart(2, '0')}:${minute.toString().padStart(2, '0')}",
                    hour = hour,
                    minute = minute,
                    selected = hour == 11 && minute == 0,
                ),
            )
        }
    }
    private val base = NotificationsView(reminderTime = "11:00", times = chips)

    @Test
    fun the_section_titles_and_hints_are_the_v1_copy() = runComposeUiTest {
        setContent { Screen(base) }

        onNodeWithText("Bestell-Erinnerung").assertExists()
        onNodeWithText("Tägliche Erinnerung an deine Bestellung").assertExists()
        onNodeWithText("Standort-Benachrichtigungen").assertExists()
        onNodeWithText("Erinnerung um 8:45 basierend auf deinem Standort").assertExists()
        onNodeWithText("Benachrichtigungs-Log").assertExists()
        onNodeWithText(
            "Zeichnet 24 Stunden lang Diagnose-Daten auf, um Probleme mit " +
                "Benachrichtigungen zu analysieren.",
        ).assertExists()
    }

    @Test
    fun the_twelve_chips_only_appear_when_the_reminder_is_enabled() = runComposeUiTest {
        var view by mutableStateOf(base)
        setContent { Screen(view) }

        onNodeWithTag("time-11:00").assertDoesNotExist()

        view = base.copy(reminderEnabled = true)
        waitForIdle()
        assertEquals(12, chips.size)
        onNodeWithTag("time-11:00").assertExists()
        onNodeWithTag("time-13:45").assertExists()
    }

    @Test
    fun the_switch_and_a_chip_hand_their_value_to_the_caller() = runComposeUiTest {
        var toggled: Boolean? = null
        var time: Pair<Int, Int>? = null
        setContent {
            NotificationsScreen(
                view = base.copy(reminderEnabled = true),
                isAndroid = false,
                onToggleReminder = { toggled = it },
                onSelectTime = { h, m -> time = h to m },
                onSetLocation = {},
                onClearLocation = {},
                onActivateLog = {},
                onSendLog = {},
                onDiscardLog = {},
                onOpenAppSettings = {},
                onAcknowledgeAlert = {},
                onBack = {},
            )
        }

        onNodeWithTag("reminder-toggle").performClick()
        assertEquals(false, toggled)
        onNodeWithTag("time-12:30").performClick()
        assertEquals(12 to 30, time)
    }

    @Test
    fun the_background_hint_is_android_only() = runComposeUiTest {
        setContent { Screen(base.copy(reminderEnabled = true), isAndroid = true) }
        onNodeWithTag("background-hint").assertExists()
        onNodeWithText("App-Einstellungen öffnen").assertExists()
    }

    @Test
    fun the_background_hint_is_absent_on_ios() = runComposeUiTest {
        setContent { Screen(base.copy(reminderEnabled = true), isAndroid = false) }
        onNodeWithTag("background-hint").assertDoesNotExist()
    }

    @Test
    fun an_unset_location_offers_the_button_and_a_resolving_one_is_disabled() = runComposeUiTest {
        var set = 0
        setContent { Screen(base.copy(locationBusy = false), onSetLocation = { set++ }) }

        onNodeWithText("Aktuellen Standort als Firmenstandort setzen").performClick()
        assertEquals(1, set)

        setContent { Screen(base.copy(locationBusy = true)) }
        onNodeWithTag("location-set").assertIsNotEnabled()
        onNodeWithText("Standort wird ermittelt...").assertExists()
    }

    @Test
    fun a_set_location_shows_the_status_and_the_remove_button() = runComposeUiTest {
        var cleared = 0
        setContent { Screen(base.copy(companyLocationSet = true), onClearLocation = { cleared++ }) }

        onNodeWithTag("location-status", useUnmergedTree = true)
            .assertTextEquals("Firmenstandort gesetzt")
        onNodeWithText("Standort entfernen").performClick()
        assertEquals(1, cleared)
    }

    @Test
    fun an_inactive_log_offers_the_two_durations() = runComposeUiTest {
        var hours: Int? = null
        setContent { Screen(base, onActivateLog = { hours = it }) }

        onNodeWithText("12 Stunden").performClick()
        assertEquals(12, hours)
        onNodeWithText("24 Stunden").performClick()
        assertEquals(24, hours)
        onNodeWithTag("log-status").assertDoesNotExist()
    }

    @Test
    fun an_active_log_shows_the_models_status_and_no_buttons() = runComposeUiTest {
        setContent {
            Screen(base.copy(logActive = true, logStatus = "Aufzeichnung läuft bis 15.12., 10:00 (4 Einträge)"))
        }

        onNodeWithTag("log-status", useUnmergedTree = true)
            .assertTextEquals("Aufzeichnung läuft bis 15.12., 10:00 (4 Einträge)")
        onNodeWithTag("log-12").assertDoesNotExist()
        onNodeWithTag("log-send").assertDoesNotExist()
    }

    @Test
    fun an_expired_log_offers_sending_and_discarding() = runComposeUiTest {
        var sent = 0
        var discarded = 0
        setContent {
            Screen(
                base.copy(logExpired = true, logStatus = "Aufzeichnung abgeschlossen (2 Einträge)."),
                onSendLog = { sent++ },
                onDiscardLog = { discarded++ },
            )
        }

        onNodeWithTag("log-status", useUnmergedTree = true)
            .assertTextEquals("Aufzeichnung abgeschlossen (2 Einträge).")
        onNodeWithText("Log per E-Mail senden").performClick()
        onNodeWithText("Log verwerfen").performClick()
        assertEquals(1, sent)
        assertEquals(1, discarded)
    }

    @Test
    fun a_model_alert_is_presented_with_its_exact_copy_and_acknowledged() = runComposeUiTest {
        var acked = 0
        setContent {
            Screen(
                base.copy(alert = Alert("Berechtigung fehlt", "Benachrichtigungen werden für diese Funktion benötigt. Bitte in den Einstellungen aktivieren.")),
                onAcknowledgeAlert = { acked++ },
            )
        }

        onNodeWithTag("alert-title", useUnmergedTree = true).assertTextEquals("Berechtigung fehlt")
        onNodeWithText("OK").performClick()
        assertEquals(1, acked)
    }

    @Test
    fun synthetic_controls_only_appear_in_a_test_build_and_report_what_was_run() = runComposeUiTest {
        var calls = emptyList<String>()
        var result by mutableStateOf<String?>(null)
        setContent {
            NotificationsScreen(
                view = base,
                isAndroid = false,
                onToggleReminder = {},
                onSelectTime = { _, _ -> },
                onSetLocation = {},
                onClearLocation = {},
                onActivateLog = {},
                onSendLog = {},
                onDiscardLog = {},
                onOpenAppSettings = {},
                onAcknowledgeAlert = {},
                onBack = {},
                syntheticReminderTest = true,
                syntheticResult = result,
                onSyntheticReminder = { h, m, inside, hasLocation ->
                    calls = calls + "$h:$m:$inside:$hasLocation"
                    result = "ergebnis"
                },
            )
        }

        onNodeWithTag("synthetic-no-location-0845").performScrollTo().performClick()
        onNodeWithTag("synthetic-location-0839").performScrollTo().performClick()
        onNodeWithTag("synthetic-location-0840").performScrollTo().performClick()
        onNodeWithTag("synthetic-location-0845").performScrollTo().performClick()
        onNodeWithTag("synthetic-location-0850").performScrollTo().performClick()
        onNodeWithTag("synthetic-location-0851").performScrollTo().performClick()
        assertEquals(
            listOf(
                "8:45:true:false",
                "8:39:true:true",
                "8:40:true:true",
                "8:45:true:true",
                "8:50:true:true",
                "8:51:true:true",
            ),
            calls,
        )
        onNodeWithTag("synthetic-result").performScrollTo().assertTextEquals("ergebnis")
    }

    @Test
    fun synthetic_controls_are_hidden_in_normal_builds() = runComposeUiTest {
        setContent { Screen(base) }
        onNodeWithTag("synthetic-no-location-0845").assertDoesNotExist()
    }

    @Composable private fun Screen(
        view: NotificationsView,
        isAndroid: Boolean = false,
        onSetLocation: () -> Unit = {},
        onClearLocation: () -> Unit = {},
        onActivateLog: (Int) -> Unit = {},
        onSendLog: () -> Unit = {},
        onDiscardLog: () -> Unit = {},
        onAcknowledgeAlert: () -> Unit = {},
    ) = NotificationsScreen(
        view = view,
        isAndroid = isAndroid,
        onToggleReminder = {},
        onSelectTime = { _, _ -> },
        onSetLocation = onSetLocation,
        onClearLocation = onClearLocation,
        onActivateLog = onActivateLog,
        onSendLog = onSendLog,
        onDiscardLog = onDiscardLog,
        onOpenAppSettings = {},
        onAcknowledgeAlert = onAcknowledgeAlert,
        onBack = {},
    )
}
