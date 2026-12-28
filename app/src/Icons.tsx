const line = {
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.7,
  strokeLinecap: "round",
  strokeLinejoin: "round",
  "aria-hidden": true,
} as const;

export const Search = () => (
  <svg viewBox="0 0 20 20" {...line}><circle cx="8.500" cy="8.500" r="5.500" /><path d="m13 13 4 4" /></svg>
);
export const Plus = () => <svg viewBox="0 0 20 20" {...line}><path d="M10 4v12M4 10h12" /></svg>;
export const Sliders = () => (
  <svg viewBox="0 0 20 20" {...line}>
    <path d="M3 6h7m4 0h3M3 14h3m4 0h7" /><circle cx="12" cy="6" r="2" /><circle cx="8" cy="14" r="2" />
  </svg>
);
export const Funnel = () => <svg viewBox="0 0 20 20" {...line}><path d="M3 5h14l-5.500 6.500V16l-3-1.500v-3Z" /></svg>;
export const Check = () => <svg viewBox="0 0 20 20" {...line} strokeWidth={2.6}><path d="m4.500 10.500 3.700 3.700 7.300-8" /></svg>;
export const Back = () => <svg viewBox="0 0 20 20" {...line}><path d="M16 10H4m5-5-5 5 5 5" /></svg>;
export const Play = () => <svg viewBox="0 0 20 20" fill="currentColor" aria-hidden><path d="M6 3.800v12.400c0 .8.900 1.300 1.600.8l9-6.200c.6-.4.6-1.200 0-1.600l-9-6.200c-.7-.5-1.600 0-1.600.8Z" /></svg>;
export const Close = () => <svg viewBox="0 0 20 20" {...line}><path d="m5 5 10 10M15 5 5 15" /></svg>;
