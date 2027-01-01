// Keep the scrolling element alive through a wheel gesture and its momentum.
// Only passive refreshes wait. Navigation and actions still render immediately.
type Pending = { page: Element | null; paint: () => void };
type Motion = { timer?: number; composing?: Element; pending?: Pending };
const motion = new WeakMap<HTMLElement, Motion>();

export function watchScrolling(root: HTMLElement): void {
  if (motion.has(root)) return;
  const state: Motion = {};
  motion.set(root, state);
  const flush = () => {
    if (state.timer !== undefined || state.composing?.isConnected) return;
    const pending = state.pending;
    state.pending = undefined;
    if (pending && root.isConnected && root.firstElementChild === pending.page) pending.paint();
  };
  const moving = () => {
    if (state.timer !== undefined) window.clearTimeout(state.timer);
    state.timer = window.setTimeout(() => {
      state.timer = undefined;
      flush();
    }, 160);
  };
  root.addEventListener('scroll', moving, { passive: true, capture: true });
  root.addEventListener('wheel', moving, { passive: true, capture: true });
  // Some input methods commit their last input after compositionend.
  root.addEventListener('compositionstart', event => {
    if (event.target instanceof Element) state.composing = event.target;
  }, true);
  const finish = (event: Event) => {
    if (!state.composing || event.target !== state.composing) return;
    state.composing = undefined;
    setTimeout(flush, 0);
  };
  root.addEventListener('compositionend', finish, true);
  root.addEventListener('focusout', finish, true);
}

export function afterScrolling(root: HTMLElement, paint: () => void): void {
  const state = motion.get(root);
  if (state?.timer === undefined && !state?.composing?.isConnected) paint();
  else state.pending = { page: root.firstElementChild, paint };
}
