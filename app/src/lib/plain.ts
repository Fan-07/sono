// Errors in words anyone understands. Most of what the backend says is written for people
// already; this catches what isn't (crashes, codes, addresses) before it reaches the screen.

const RULES: [RegExp, string][] = [
  [/panicked|JoinError|task \d+ |unwrap\(\)|char boundary|out of (range|bounds)|poisoned|internal error/i, "Something went wrong inside Sono. Try that again."],
  [/no space left|os error (28|112)\b|disk full/i, "There's no room left on this device."],
  [/permission denied|os error (13|5)\b|access is denied|read-only file system|os error 30\b/i, "Sono isn't allowed to change that file."],
  [/no such file|os error (2|3)\b|cannot find the (file|path)/i, "That file isn't there any more. It may have been moved or deleted."],
  [/timed? ?out|deadline/i, "That took too long. Check your connection and try again."],
  [/\b429\b|too many requests/i, "That service is busy right now. Try again in a minute."],
  [/\bdns\b|resolve host|connection (refused|reset|closed|aborted)|network is unreachable|\btls\b|certificate|error sending request|failed to fetch|\bcurl\b/i, "Couldn't connect. Check your internet and try again."],
  [/(http|status)( status)?( code)?:? ?\d{3}/i, "That service isn't answering right now. Try again later."],
  [/expected (value|ident|`)|at line \d+ column|missing field|invalid type|json/i, "Sono got an answer it couldn't read. Try again."],
  [/(Type|Reference|Range|Syntax)Error|undefined|\[object|is not a function|cannot read propert/i, "Something went wrong inside Sono. Try that again."],
];

/** What to show for this error. Messages already in plain words come back as they are. */
export function plain(message: string): string {
  const m = message.trim();
  if (!m) return "Something went wrong. Try that again.";
  for (const [technical, words] of RULES) if (technical.test(m)) return words;
  return m;
}

/** How long a message stays up: long enough to read it. */
export function readingTime(text: string, button = false): number {
  return Math.min(9000, Math.max(button ? 4500 : 1800, 900 + text.length * 55));
}
