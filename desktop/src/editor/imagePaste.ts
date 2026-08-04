/**
 * STUB — Wave 5. Clipboard-image paste into the composer.
 *
 * Paste and drag-drop ship before any screen-capture API, so first run never
 * shows a permission dialog for a feature the user has not asked for.
 */
export interface ImagePasteResult {
  /** Vault-relative attachment path, e.g. attachments/2026/08/<hash>.png */
  relPath: string;
  /** Markdown to insert at the caret. */
  markdown: string;
}

export async function handleImagePaste(_e: ClipboardEvent): Promise<ImagePasteResult | null> {
  throw new Error('Wave 5: imagePaste not implemented');
}
