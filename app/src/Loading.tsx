import { useEffect, useState } from "react";
import asleep from "../../logo/pugplay-pug-asleep.svg";
import awake from "../../logo/pugplay-pug.svg";

/** Covers the window until the library is there. Then the pug wakes up, and it goes. */
export function Loading({ ready }: { ready: boolean }) {
  const [step, setStep] = useState<"shown" | "leaving" | "gone">("shown");
  useEffect(() => {
    if (!ready) return;
    // Not tied to the animations ending, as those can be turned off.
    const timers = [setTimeout(() => setStep("leaving"), 500), setTimeout(() => setStep("gone"), 660)];
    return () => timers.forEach(clearTimeout);
  }, [ready]);
  if (step === "gone") return null;
  return (
    <div className={step === "leaving" ? "loading leaving" : "loading"} role="status" aria-label="Loading PugPlay">
      {/* The two line up exactly, so the awake one simply appears on top. */}
      <div className={ready ? "wake" : undefined}>
        <img src={asleep} alt="" />
        <img src={awake} alt="" />
      </div>
    </div>
  );
}
