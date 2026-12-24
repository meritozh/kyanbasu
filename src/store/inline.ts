// AppKit can send a marked selection before composition starts and an
// implicit commit of the raw preedit just before blur. Resolve both after
// the native events from that turn, without delaying normal typing.
export function inlineEvents(send: (event: object) => void, frame = requestAnimationFrame) {
  let pending: { start: number; end: number } | null = null;
  let change = 0;
  let mark = "";
  return {
    select(start: number, end: number) {
      if (mark) return;
      const range = { start, end };
      pending = range;
      frame(() => {
        if (pending !== range) return;
        pending = null;
        send(range);
      });
    },
    compose(text: string) {
      pending = null;
      mark = text;
      send({ text });
    },
    input(value: string, base: string, start: number, end: number) {
      // AppKit may already be reporting the caret in the new string.
      // Apply that position after the edit when it bounds the changed text.
      const range = pending;
      pending = null;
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
      pending = null;
      change++;
    },
  };
}
