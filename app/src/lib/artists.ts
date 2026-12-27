// The names in a song's artist line, so each one can be tapped by itself.

/** Names with a comma of their own (the same ones as in sono-core's catalog.rs). */
const WHOLE = ["Tyler, The Creator", "Earth, Wind & Fire", "Crosby, Stills, Nash & Young", "Emerson, Lake & Palmer", "Peter, Paul and Mary"];

export type Named = { name: string; /** what comes before it: "", ", ", " feat. " */ before: string };

/** "Mira Vale, Ostrava feat. Juno" is three artists. "A & B" stays one: it's often a band. */
export function artistNames(line: string): Named[] {
  const out: Named[] = [];
  let rest = line.trim();
  let before = "";
  while (rest) {
    const whole = WHOLE.find((w) => rest.toLowerCase().startsWith(w.toLowerCase()) && !/^[\p{L}\p{N}]/u.test(rest.slice(w.length)));
    const from = whole?.length ?? 0;
    const sep = /\s*[,;]\s*|\s+(?:feat|ft)\.?\s+|\s+featuring\s+/i.exec(rest.slice(from));
    const end = sep ? from + sep.index : rest.length;
    const name = rest.slice(0, end).trim();
    if (name) {
      out.push({ name, before: out.length ? before : "" });
      before = "";
    }
    if (!sep) break;
    before ||= sep[0];
    rest = rest.slice(end + sep[0].length);
  }
  return out;
}

/** The first of two artists written as one ("The Quiet Hours & Juno Park"), for when nobody goes
 *  by the whole name. The same name again when there's only one. */
export function firstOf(name: string): string {
  return name.split(/\s+(?:&|x|and|\/)\s+/i)[0].trim() || name;
}

/** Whether there's anybody to look up. */
export const isKnown = (name: string) => !/^unknown( artist)?$|^various artists$/i.test(name.trim()) && !!name.trim();
