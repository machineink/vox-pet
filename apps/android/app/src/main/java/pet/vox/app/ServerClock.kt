package pet.vox.app

import kotlin.math.abs
import kotlin.math.roundToLong

/**
 * The server's clock is the only one that counts. Each response carries
 * `server_time`; this keeps the offset from the local clock and gives server
 * time for every prediction. Same rule as apps/web/src/clock.ts.
 */
class ServerClock(private val local: () -> Long = System::currentTimeMillis) {
    private var offset = 0.0
    private var known = false

    /** Records a server time seen in a response that arrived after `rtt` ms. */
    @Synchronized
    fun observe(serverTime: Long, rtt: Long = 0) {
        // The server stamped the response about halfway through the round trip.
        val estimate = serverTime + rtt / 2.0 - local()
        // Smooth small jitter; jump on the first reading or a big change (device clock set).
        offset = if (!known || abs(estimate - offset) > 5_000) estimate else offset * 0.8 + estimate * 0.2
        known = true
    }

    /** Server time now, in whole milliseconds. */
    @Synchronized
    fun now(): Long = (local() + offset).roundToLong()
}
