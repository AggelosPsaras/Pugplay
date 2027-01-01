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

/** League calls a chroma "Skin (Ruby)", and only "Ruby" is news beside its skin. */
export function chromaName(skin: Skin, chroma: Chroma) {
  const rest = chroma.name.startsWith(skin.name) ? chroma.name.slice(skin.name.length).trim() : chroma.name;
  return rest.replace(/^\((.+)\)$/, "$1") || chroma.name;
}

/** `plain` makes names easy to compare. */
export function filtered(all: Champion[], filter: Filter, query: string, choices: Choices, saved: Choices, plain: (s: string) => string) {
  const q = plain(query);
  return all.filter((c) =>
    plain(c.name).includes(q) && (filter === "all" || (filter === "skins" ? hasSkins(c) : noneChosen(c, choices, saved))));
}
