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
  if (!lastScan) return "Not scanned yet";
  const m = Math.max(0, Math.floor((now / 1000 - lastScan) / 60));
  if (m < 1) return "Last scan: just now";
  if (m < 60) return `Last scan: ${m} min ago`;
  if (m < 24 * 60) return `Last scan: ${Math.floor(m / 60)} h ago`;
  return `Last scan: ${ago(lastScan).toLowerCase()}`;
}
