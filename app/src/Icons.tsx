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
export const Close = () => <svg viewBox="0 0 20 20" {...line}><path d="m5 5 10 10M15 5 5 15" /></svg>;
