/** The pug sleeps until a game is running. */
export function Logo({ awake }: { awake: boolean }) {
  return (
    <svg className={awake ? "pug awake" : "pug"} viewBox="0 0 64 64" fill="none" stroke="currentColor" strokeWidth="3.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path className="ears" d="M17 15C10 13 5 19 7 30c.6 3 3 4 5 2M47 15c7-2 12 4 10 15-.6 3-3 4-5 2" />
      <path d="M17 15c4-5 9-7 15-7s11 2 15 7c5 6 6 14 5 22-1.500 12-10 19-20 19s-18.500-7-20-19c-1-8 0-16 5-22Z" />
      <path d="M27 17c3 2.600 7 2.600 10 0" />
      <path d="M32 40c-4 0-9 1-11 5M32 40c4 0 9 1 11 5M32 38v6" />
      <path d="M27 34.500c0-2 10-2 10 0s-3 4.500-5 4.500-5-2.500-5-4.500Z" fill="currentColor" stroke="none" />
      <g className="open" fill="currentColor" stroke="none"><circle cx="21.500" cy="29.500" r="3.700" /><circle cx="42.500" cy="29.500" r="3.700" /></g>
      <path className="closed" d="M17.500 29.500c2 2.400 6 2.400 8 0M38.500 29.500c2 2.400 6 2.400 8 0" strokeWidth="3" />
    </svg>
  );
}
