export interface ParsedBookmark {
  text: string;
  url: string | null;
}

type Unknown = unknown;

const TEXT_KEYS = ['full_text', 'text', 'tweet.full_text', 'tweet.text', 'content'];
const URL_KEYS = ['url', 'link', 'tweet_url', 'expanded_url'];
const ID_KEYS = ['id', 'id_str', 'tweet.id', 'tweet.id_str'];

function asRecord(value: Unknown): Record<string, Unknown> | null {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, Unknown>)
    : null;
}

function readAt(entry: Record<string, Unknown>, dotted: string): Unknown {
  let current: Unknown = entry;
  for (const key of dotted.split('.')) {
    const rec = asRecord(current);
    if (!rec) return undefined;
    current = rec[key];
  }
  return current;
}

function firstString(entry: Record<string, Unknown>, keys: string[]): string | null {
  for (const key of keys) {
    const value = readAt(entry, key);
    if (typeof value === 'string' && value.trim() !== '') return value;
  }
  return null;
}

function firstId(entry: Record<string, Unknown>): string | null {
  for (const key of ID_KEYS) {
    const value = readAt(entry, key);
    if (typeof value === 'string' && value.trim() !== '') return value;
    if (typeof value === 'number' && Number.isFinite(value)) return String(value);
  }
  return null;
}

function pushEntry(out: ParsedBookmark[], item: Unknown): void {
  try {
    const entry = asRecord(item);
    if (!entry) return;
    const text = firstString(entry, TEXT_KEYS);
    if (text === null) return;
    let url = firstString(entry, URL_KEYS);
    if (url === null) {
      const id = firstId(entry);
      if (id !== null) url = `https://x.com/i/status/${id}`;
    }
    out.push({ text, url });
  } catch {
    // A malformed entry must not abort the import of the rest.
  }
}

function extractBookmarks(json: Unknown): ParsedBookmark[] {
  const out: ParsedBookmark[] = [];
  if (Array.isArray(json)) {
    for (const item of json) pushEntry(out, item);
    return out;
  }
  const root = asRecord(json);
  if (!root) return out;
  for (const key of ['bookmarks', 'tweets', 'data']) {
    const value = root[key];
    if (Array.isArray(value)) {
      for (const item of value) pushEntry(out, item);
      return out;
    }
  }
  return out;
}

/**
 * Parse an exported X/Twitter bookmarks JSON file. The export shape has
 * changed repeatedly and third-party exporters differ, so parsing is defensive:
 * bad records are skipped, and only the whole-file parse failure throws.
 */
export function parseBookmarks(json: string): ParsedBookmark[] {
  let parsed: Unknown;
  try {
    parsed = JSON.parse(json);
  } catch {
    throw new Error('The selected file is not valid JSON');
  }
  return extractBookmarks(parsed);
}
