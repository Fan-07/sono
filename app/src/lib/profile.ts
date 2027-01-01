// What somebody tells Sono about themselves: a name and a picture, both optional. It's only for
// how Sono looks to them. There's no account, and it's kept on this device.
import { face } from "./faces";

export type Profile = {
  /** "" when they gave none. */
  name: string;
  /** "face:cat" (a ready-made one, faces.ts), a picture of their own (a data: address), or null:
   *  then the first letter of their name is the picture. */
  picture: string | null;
};

export const LONGEST = 30;

export const tidyName = (s: string) => [...s.replace(/\s+/g, " ").trim()].slice(0, LONGEST).join("").trim();

const tidyPicture = (p: unknown) =>
  typeof p === "string" && (/^data:image\//.test(p) || (p.startsWith("face:") && face(p.slice(5)))) ? p : null;

/** Reads what was saved; anything damaged is left out. */
export function readProfile(saved: string | null): Profile {
  try {
    const p = JSON.parse(saved ?? "null");
    return { name: typeof p?.name === "string" ? tidyName(p.name) : "", picture: tidyPicture(p?.picture) };
  } catch {
    return { name: "", picture: null };
  }
}

/** The letter that stands in for a picture, "" without a name. */
export const initial = (name: string) => name.match(/[\p{L}\p{N}]/u)?.[0]?.toUpperCase() ?? "";
