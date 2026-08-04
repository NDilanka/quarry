/**
 * Clipboard-image paste into the composer.
 *
 * Uses the webview's own paste event, not the Tauri clipboard plugin: the
 * clipboard API hands back an already-encoded PNG/JPEG blob directly, while
 * `readImage()` returns raw RGBA that would have to be re-encoded in JS. Paste
 * and drag-drop also need no permission at all, which is why they ship before
 * any screen-capture feature — first run never shows a permission dialog for
 * something the user has not asked for.
 */
import { putAttachment } from '../api/bindings';

export interface ImagePasteResult {
  /** Vault-relative attachment path, e.g. attachments/2026/08/<hash>.png */
  relPath: string;
  /** Markdown to insert at the caret. */
  markdown: string;
}

/** True when the clipboard carries at least one image file item. */
export function hasImageItem(e: ClipboardEvent): boolean {
  const items = e.clipboardData?.items ?? [];
  for (const it of items) {
    if (it.kind === 'file' && it.type.startsWith('image/')) return true;
  }
  return false;
}

export async function handleImagePaste(e: ClipboardEvent): Promise<ImagePasteResult | null> {
  const items = e.clipboardData?.items ?? [];
  for (const it of items) {
    if (it.kind !== 'file' || !it.type.startsWith('image/')) continue;
    const file = it.getAsFile();
    if (!file) continue;
    const buf = await file.arrayBuffer();
    const bytes = new Uint8Array(buf);
    let ext = it.type.split('/')[1] ?? 'png';
    if (ext === 'jpeg') ext = 'jpg';
    const relPath = await putAttachment(bytes, ext);
    return { relPath, markdown: `![](${relPath})` };
  }
  return null;
}
