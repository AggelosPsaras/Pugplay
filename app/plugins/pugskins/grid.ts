export type Chroma = { id: number; name: string; colors: string[] };
/** `chromas` are the owned ones. */
export type Skin = { id: number; name: string; tile: string; chromas: Chroma[] };
/** The default skin is always first, and the rest are owned. */
export type Champion = { id: number; name: string; skins: Skin[] };
/** Skins by champion. */
export type Choices = Record<number, number>;
export type Filter = "all" | "skins" | "none";

export const isDefault = (c: Champion, skin: number) => skin === c.skins[0].id;

/** What the player chose here, or else what League has. */
export const current = (c: Champion, choices: Choices, saved: Choices): number | undefined => choices[c.id] ?? saved[c.id];

/** Whether there is anything to choose from. */
export const hasSkins = (c: Champion) => c.skins.length > 1 || c.skins[0].chromas.length > 0;

/** Choosing the default skin here is a choice too, but League having it isn't. */
export const noneChosen = (c: Champion, choices: Choices, saved: Choices) =>
  hasSkins(c) && choices[c.id] === undefined && (saved[c.id] === undefined || isDefault(c, saved[c.id]));

/** Chosen here, but League has something else. League shows the default skin if it has nothing. */
export const differs = (c: Champion, choices: Choices, saved: Choices) =>
  choices[c.id] !== undefined && choices[c.id] !== (saved[c.id] ?? c.skins[0].id);

/** The skin and chroma behind a number. Nothing if it isn't owned, which League can still have saved. */
export function find(c: Champion, id: number | undefined): { skin: Skin; chroma?: Chroma } | undefined {
  for (const skin of c.skins) {
    if (skin.id === id) return { skin };
    const chroma = skin.chromas.find((x) => x.id === id);
    if (chroma) return { skin, chroma };
  }
}

/** Was saved from here and is still wanted, but League has another one now. */
export const overwritten = (c: Champion, choices: Choices, saved: Choices, sent: Choices) =>
  differs(c, choices, saved) && sent[c.id] === choices[c.id];

/** What a save would change. */
export const pending = (all: Champion[], choices: Choices, saved: Choices): Choices =>
  Object.fromEntries(all.filter((c) => differs(c, choices, saved)).map((c) => [c.id, choices[c.id]]));

/** Without the choices League doesn't have, so it goes by what League has. */
export const discarded = (all: Champion[], choices: Choices, saved: Choices): Choices =>
  Object.fromEntries(all.filter((c) => choices[c.id] !== undefined && !differs(c, choices, saved)).map((c) => [c.id, choices[c.id]]));

/** A skin for every champion that has any, and one of its chromas or none. `random` is like Math.random. */
export function randomized(all: Champion[], choices: Choices, random: () => number): Choices {
  const one = <T,>(a: T[]) => a[Math.floor(random() * a.length)];
  const next = { ...choices };
  for (const c of all.filter(hasSkins)) {
    const skin = one(c.skins.length > 1 ? c.skins.slice(1) : c.skins);
    next[c.id] = one([skin.id, ...skin.chromas.map((x) => x.id)]);
  }
  return next;
}

/** The default skin for every champion that has another one now. */
export function reset(all: Champion[], choices: Choices, saved: Choices): Choices {
  const next = { ...choices };
  for (const c of all) if (!isDefault(c, current(c, choices, saved) ?? c.skins[0].id)) next[c.id] = c.skins[0].id;
  return next;
}

/** League calls a chroma "Skin (Ruby)", and only "Ruby" is news beside its skin. */
export function chromaName(skin: Skin, chroma: Chroma) {
  const rest = chroma.name.startsWith(skin.name) ? chroma.name.slice(skin.name.length).trim() : chroma.name;
  return rest.replace(/^\((.+)\)$/, "$1") || chroma.name;
}

/** A skin's name for reading. */
export function skinName(c: Champion, id: number | undefined) {
  const at = find(c, id);
  if (id !== undefined && !at) return "A skin you don't own";
  if (!at) return "Default";
  const name = isDefault(c, at.skin.id) ? "Default" : at.skin.name;
  return at.chroma ? `${name}, ${chromaName(at.skin, at.chroma)}` : name;
}

/** `plain` makes names easy to compare. */
export function filtered(all: Champion[], filter: Filter, query: string, choices: Choices, saved: Choices, plain: (s: string) => string) {
  const q = plain(query);
  return all.filter((c) =>
    plain(c.name).includes(q) && (filter === "all" || (filter === "skins" ? hasSkins(c) : noneChosen(c, choices, saved))));
}
