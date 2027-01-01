/**
 * Names for the fields in settings rows.
 *
 * A row is a caption and a value side by side (`.info-row` > `.info-key` +
 * `.info-val`), not a `<label>`. This ties each field in the value cell to the
 * caption with `aria-labelledby`, so assistive technology reads the caption on
 * screen. A field that already has a name is left alone.
 */

const FIELDS = 'select, textarea, input:not([type="hidden"])';
const ID_PREFIX = 'ex-row-caption-';

function hasOwnName(field: Element, root: ParentNode): boolean {
  if (field.getAttribute('aria-label')?.trim() || field.getAttribute('aria-labelledby')?.trim()) return true;
  if (field.closest('label')) return true;
  const id = field.getAttribute('id');
  return !!id && Array.from(root.querySelectorAll('label[for]')).some((label) => label.getAttribute('for') === id);
}

export function labelSettingRows(root: ParentNode): void {
  // Ids are handed out in document order from zero on every pass, so the same
  // screen gets the same ids each time it is rendered.
  let next = 0;
  root.querySelectorAll('.info-row').forEach((row) => {
    const key = row.querySelector('.info-key');
    if (!key) return;
    const fields = Array.from(row.querySelectorAll(FIELDS)).filter((field) => !hasOwnName(field, root));
    if (fields.length === 0) return;
    // The caption text itself, without the "locked" badge that can sit beside it.
    const first = key.firstElementChild;
    const caption = first && first.tagName === 'SPAN' && first.textContent?.trim() ? first : key;
    if (!caption.textContent?.trim()) return;
    if (!caption.getAttribute('id')) caption.setAttribute('id', `${ID_PREFIX}${next++}`);
    const captionId = caption.getAttribute('id') ?? '';
    for (const field of fields) field.setAttribute('aria-labelledby', captionId);
  });
}
