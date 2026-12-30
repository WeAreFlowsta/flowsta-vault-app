/** The gap between a button and the panel it opens. */
const GAP = 8;

/**
 * Whether a panel opens above its button: only where the window ends
 * before it would, and there is room for it above.
 */
export function opensAbove(button: { top: number; bottom: number }, height: number, windowHeight: number): boolean {
  return button.bottom + GAP + height > windowHeight && button.top - GAP - height >= 0;
}
