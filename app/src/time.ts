export function duration(secs: number): string {
  const m = Math.floor(secs / 60);
  if (m < 1) return "";
  if (m < 60) return `${m} min`;
  const h = Math.floor(m / 60);
  return h < 10 && m % 60 ? `${h} h ${m % 60} min` : `${h.toLocaleString()} h`;
}

export function ago(unix: number): string {
  if (!unix) return "";
  const day = (d: Date) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const then = new Date(unix * 1000);
  const days = Math.round((day(new Date()) - day(then)) / 86_400_000);
  if (days <= 0) return "Today";
  if (days === 1) return "Yesterday";
  if (days < 30) return `${days} days ago`;
  return then.toLocaleDateString(undefined, { month: "short", year: "numeric" });
}

/** When the last scan ran. `now` is in milliseconds. */
export function scanText(lastScan: number | null, now: number): string {
  return lastScan ? `Last scan: ${since(lastScan, now)}` : "Not scanned yet";
}

/** "5 min ago", for the middle of a sentence. `now` is in milliseconds. */
export function since(unix: number, now: number): string {
  const m = Math.max(0, Math.floor((now / 1000 - unix) / 60));
  if (m < 1) return "just now";
  if (m < 60) return `${m} min ago`;
  if (m < 24 * 60) return `${Math.floor(m / 60)} h ago`;
  return ago(unix).toLowerCase();
}
