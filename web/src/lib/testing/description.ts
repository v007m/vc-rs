/** The text `element` is described by: its `aria-describedby` targets' text, in order. */
export function description(element: Element): string {
  return (element.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => element.ownerDocument.getElementById(id)?.textContent?.replace(/\s+/g, ' ').trim())
    .filter(Boolean)
    .join(' ');
}
