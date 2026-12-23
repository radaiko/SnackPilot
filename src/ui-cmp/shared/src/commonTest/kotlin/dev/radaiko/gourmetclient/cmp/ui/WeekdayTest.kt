package dev.radaiko.gourmetclient.cmp.ui

import kotlin.test.Test
import kotlin.test.assertEquals

class WeekdayTest {

    @Test
    fun labels_iso_dates_with_german_short_weekdays() {
        // 2026-12-14 is a Monday; the demo data the core generates starts there.
        assertEquals("Mo", Weekday.short("2026-12-14"))
        assertEquals("Di", Weekday.short("2026-12-15"))
        assertEquals("Fr", Weekday.short("2026-12-18"))
        assertEquals("Sa", Weekday.short("2026-12-19"))
        assertEquals("So", Weekday.short("2026-12-20"))
    }

    @Test
    fun handles_month_and_year_boundaries() {
        assertEquals("Do", Weekday.short("2026-12-31"))
        assertEquals("Fr", Weekday.short("2027-01-01"))
        assertEquals("Mo", Weekday.short("2024-01-01"))
    }

    @Test
    fun day_of_month_drops_the_leading_zero() {
        assertEquals("14", Weekday.dayOfMonth("2026-12-14"))
        assertEquals("1", Weekday.dayOfMonth("2027-01-01"))
        assertEquals("10", Weekday.dayOfMonth("2027-01-10"))
    }
}
