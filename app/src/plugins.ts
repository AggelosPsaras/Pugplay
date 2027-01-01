import type { ComponentType } from "react";
import { api } from "./api";

export type Manifest = {
  id: string;
  name: string;
  version: string;
  description: string;
  icon: string;
  entry: string;
  minPugplay: string;
};

/** `manifest` is null if the plugin can't be used at all. */
export type Plugin = { id: string; manifest: Manifest | null; state: "off" | "starting" | "on" | "failed"; error: string | null };

/** What a plugin's page gets. */
export type PageProps = {
  /** Asks the plugin's own code outside the page. */
  call: <T>(name: string, args?: unknown) => Promise<T>;
  /** Shows a message at the bottom of the window. */
  onError: (e: unknown) => void;
};

// Found while building, so nothing else can be loaded. A page loads when it is first opened.
const PAGES = import.meta.glob<{ default: ComponentType<PageProps> }>("../plugins/*/*.tsx");
const ICONS = import.meta.glob<string>("../plugins/*/*.{svg,png}", { eager: true, query: "?url", import: "default" });

export const iconOf = (m: Manifest | null) => (m ? ICONS[`../plugins/${m.id}/${m.icon}`] : undefined);

export async function loadPage(m: Manifest) {
  const load = PAGES[`../plugins/${m.id}/${m.entry}`];
  const page = load && (await load()).default;
  if (!page) throw new Error(`Its page ${m.entry} is missing`);
  return { default: page };
}

export const caller = (id: string): PageProps["call"] => (name, args = null) => api.callPlugin(id, name, args);
