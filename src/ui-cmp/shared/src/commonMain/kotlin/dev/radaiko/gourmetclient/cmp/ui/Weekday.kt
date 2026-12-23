package dev.radaiko.gourmetclient.cmp.ui

/**
 * Date helpers for the day strip. The core hands out ISO `yyyy-MM-dd` keys and owns every
 * calendar decision (which days exist, what "today" means, the cutoff). The shell only needs
 * to *label* a key, so this stays a pure function on the string — no clock, no time zone,
 * nothing that could disagree with the core across a midnight.
 */
object Weekday {
    private val GERMAN_SHORT = listOf("Mo", "Di", "Mi", "Do", "Fr", "Sa", "So")

    /** Day of week for an ISO date, Monday = 0. Day arithmetic, so it works on any platform. */
    fun dayOfWeekIndex(isoDate: String): Int {
        val parts = isoDate.split("-")
        require(parts.size == 3) { "expected yyyy-MM-dd, got '$isoDate'" }
        val year = parts[0].toInt()
        val month = parts[1].toInt()
        val day = parts[2].toInt()
        require(month in 1..12 && day in 1..31) { "invalid date '$isoDate'" }

        // Zeller's congruence, with January/February shifted to months 13/14 of the prior year.
        val (y, m) = if (month < 3) (year - 1) to (month + 12) else year to month
        val k = y % 100
        val j = y / 100
        val h = (day + (13 * (m + 1)) / 5 + k + k / 4 + j / 4 + 5 * j) % 7
        // h: 0 = Saturday ... 6 = Friday. Convert to Monday = 0.
        return (h + 5) % 7
    }

    fun short(isoDate: String): String = GERMAN_SHORT[dayOfWeekIndex(isoDate)]

    fun dayOfMonth(isoDate: String): String =
        isoDate.substringAfterLast('-').trimStart('0').ifEmpty { "0" }
}
