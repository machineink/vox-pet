// The server's clock is the only one that counts. Each response carries
// `server_time`; we keep the offset from the local clock and use server time
// for every prediction.

export class ServerClock {
  private offset = 0;
  private known = false;

  constructor(private readonly local: () => number = Date.now) {}

  /** Records a server time seen in a response that arrived after `rtt` ms. */
  observe(serverTime: number, rtt = 0): void {
    // The server stamped the response about halfway through the round trip.
    const estimate = serverTime + rtt / 2 - this.local();
    // Smooth small jitter; jump on the first reading or a big change (device clock set).
    this.offset = !this.known || Math.abs(estimate - this.offset) > 5_000 ? estimate : this.offset * 0.8 + estimate * 0.2;
    this.known = true;
  }

  /** Server time now, in whole milliseconds. */
  now(): number {
    return Math.round(this.local() + this.offset);
  }
}
