import { useEffect, useState } from "react";
import { clock, whileVisible } from "./now";
import { shown } from "./visible";

export function Timer({ since }: { since: number }) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => whileVisible(() => setNow(Date.now()), shown), []);
  return <span className="timer">{clock(since, now)}</span>;
}
