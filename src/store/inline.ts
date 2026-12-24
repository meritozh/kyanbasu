// Touch end can precede the native edit update in the same engine turn.
// Expire only that press, leaving a later press or Escape intact.
export function inlineRestore(focus: () => void, frame = requestAnimationFrame) {
  let token = 0;
  let pending = false;
  return {
    request() { token++; pending = true; },
    cancel() { token++; pending = false; },
    endPress() {
      if (!pending) return;
      const press = token;
      frame(() => { if (press === token) pending = false; });
    },
    cleared() {
      if (!pending) return;
      pending = false;
      const edit = token;
      frame(() => { if (edit === token) focus(); });
    },
  };
}

// The Edit menu acts on the single mounted inline sink.
let cancelSelection: (() => void) | undefined;

export function cancelInlineSelection() {
  cancelSelection?.();
}

// AppKit can send a marked selection before composition starts and an
// implicit commit of the raw preedit just before blur. Resolve both after
// the native events from that turn, without delaying normal typing.
export function inlineEvents(send: (event: object) => void, frame = requestAnimationFrame) {
  let pending: { start: number; end: number } | null = null;
  const clear = () => {
    pending = null;
    if (cancelSelection === clear) cancelSelection = undefined;
  };
  let change = 0;
  let mark = "";
  return {
    select(start: number, end: number) {
      if (mark) return;
      const range = { start, end };
      pending = range;
      cancelSelection = clear;
      frame(() => {
        if (pending !== range) return;
        clear();
        send(range);
      });
    },
    compose(text: string) {
      clear();
      mark = text;
      send({ text });
    },
    input(value: string, base: string, start: number, end: number) {
      // AppKit may already be reporting the caret in the new string.
      // Apply that position after the edit when it bounds the changed text.
      const range = pending;
      clear();
      const tail = range ? value.length - range.end : 0;
      const prefix = Math.min(base.length, value.length) - tail;
      const after = range && range.start === range.end && tail >= 0 && tail <= base.length
        && base.slice(base.length - tail) === value.slice(range.end)
        && (base.slice(0, prefix) === value.slice(0, prefix)
          || (start !== end && base.length - tail === end));
      if (range && !after) send(range);
      const token = ++change;
      if (mark && value === base.slice(0, start) + mark + base.slice(end)) {
        frame(() => { if (token === change) send({ value }); });
      } else {
        send({ value });
        if (after) send(range);
      }
    },
    cancel() {
      clear();
      change++;
    },
  };
}

// AppKit already moved the caret for each native edit. Echoing it back
// can move it behind later keystrokes queued in the same burst.
export function inlineRange() {
  let previous: { value: string; start: number; end: number } | undefined;
  let range: { start: number; end: number } | undefined;
  return (input: { value: string; start: number; end: number }) => {
    const { value, start, end } = input;
    if (previous && previous.value !== value) range = undefined;
    else if (!previous || previous.start !== start || previous.end !== end) range = { start, end };
    previous = input;
    return range;
  };
}
