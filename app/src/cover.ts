/** Cover widths to choose from, in pixels. */
export const SIZES = [["Small", 120], ["Medium", 160], ["Large", 220]] as const;

/** The choice nearest to a saved width, which used to be any number. */
export function coverSize(saved: string | null): number {
  const want = Number(saved) || 160;
  return SIZES.map(([, w]) => w).reduce<number>((a, b) => (Math.abs(b - want) < Math.abs(a - want) ? b : a), SIZES[0][1]);
}
