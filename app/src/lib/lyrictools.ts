// What somebody can do about a song's lyrics: move them earlier or later when they don't fit
// the singing, and read them in another language. Both are remembered.

const SHIFTS = "sono.lyrics.shift";
/** Songs whose shift is kept: the newest. */
const KEEP = 300;
export const STEP = 0.5;
const MOST = 60;

type Shifts = [string, number][];
function shifts(): Shifts {
  try {
    const l = JSON.parse(localStorage.getItem(SHIFTS) ?? "[]");
    return Array.isArray(l) ? l.filter((x) => Array.isArray(x) && typeof x[0] === "string" && Number.isFinite(x[1])) : [];
  } catch {
    return [];
  }
}

/** How many seconds later than written this song's lines are shown (negative: earlier). */
export const shiftOf = (id: string): number => shifts().find(([k]) => k === id)?.[1] ?? 0;

/** Keep a song's shift, and give back what it became. */
export function setShift(id: string, by: number): number {
  const to = Math.max(-MOST, Math.min(MOST, Math.round(by / STEP) * STEP)) || 0;
  const rest = shifts().filter(([k]) => k !== id);
  localStorage.setItem(SHIFTS, JSON.stringify(to ? [[id, to], ...rest].slice(0, KEEP) : rest));
  return to;
}

/** "0.5 s later", as people say it. */
export const shiftLabel = (by: number): string => (by ? `${Math.abs(by)} s ${by > 0 ? "later" : "earlier"}` : "As written");

/** A song's name only says roughly how long it is. Once all of it is here and it turns out to be
 *  another cut (a video with a long intro), this is its real length; 0 while it's what was said. */
export const realLength = (said: number, heard: number, exact: boolean): number => (exact && heard > 1 && Math.abs(heard - said) > 2 ? heard : 0);

/** Further off than this (seconds), lines timed for one copy don't fit another. As in lyrics.rs. */
export const IN_TIME = 3;

/** Languages to read lyrics in: the codes Google Translate knows, by their own names. */
export const LANGUAGES: [string, string][] = [
  ["en", "English"], ["ne", "नेपाली"], ["hi", "हिन्दी"], ["ar", "العربية"], ["bn", "বাংলা"], ["zh-CN", "中文 (简体)"], ["zh-TW", "中文 (繁體)"],
  ["cs", "Čeština"], ["da", "Dansk"], ["nl", "Nederlands"], ["fil", "Filipino"], ["fi", "Suomi"], ["fr", "Français"], ["de", "Deutsch"],
  ["el", "Ελληνικά"], ["gu", "ગુજરાતી"], ["he", "עברית"], ["hu", "Magyar"], ["id", "Bahasa Indonesia"], ["it", "Italiano"], ["ja", "日本語"],
  ["ko", "한국어"], ["ms", "Bahasa Melayu"], ["mr", "मराठी"], ["no", "Norsk"], ["fa", "فارسی"], ["pl", "Polski"], ["pt", "Português"],
  ["pa", "ਪੰਜਾਬੀ"], ["ro", "Română"], ["ru", "Русский"], ["es", "Español"], ["sw", "Kiswahili"], ["sv", "Svenska"], ["ta", "தமிழ்"],
  ["te", "తెలుగు"], ["th", "ไทย"], ["tr", "Türkçe"], ["uk", "Українська"], ["ur", "اردو"], ["vi", "Tiếng Việt"],
];
export const languageName = (code: string): string => LANGUAGES.find(([c]) => c === code)?.[1] ?? code;

/** The language from the list that fits what the device is set to. */
export function ownLanguage(device: string): string {
  const d = device.toLowerCase();
  if (/^zh\b/.test(d)) return /tw|hk|hant/.test(d) ? "zh-TW" : "zh-CN";
  const short = d.split("-")[0];
  const same: Record<string, string> = { nb: "no", nn: "no", iw: "he", tl: "fil", in: "id" };
  const code = same[short] ?? short;
  return LANGUAGES.some(([c]) => c === code) ? code : "en";
}

/** What to show under each line: nothing where it says the same thing again. */
export const worthShowing = (lines: string[], said: string[]): string[] => {
  const bare = (s: string) => s.toLowerCase().replace(/[^\p{L}\p{M}\p{N}]+/gu, "");
  return lines.map((l, i) => (said[i] && bare(said[i]) !== bare(l) ? said[i] : ""));
};
