// AppKit can send a marked selection before composition starts and an
// implicit commit of the raw preedit just before blur. Resolve both after
// the native events from that turn, without delaying normal typing.
export function inlineEvents(send: (event: object) => void, frame = requestAnimationFrame) {
  let selection = 0;
  let change = 0;
  let mark = "";
  return {
    select(start: number, end: number) {
      if (mark) return;
      const token = ++selection;
      frame(() => { if (token === selection) send({ start, end }); });
    },
    compose(text: string) {
      selection++;
      mark = text;
      send({ text });
    },
    input(value: string, base: string, start: number, end: number) {
      selection++;
      const token = ++change;
      if (mark && value === base.slice(0, start) + mark + base.slice(end)) {
        frame(() => { if (token === change) send({ value }); });
      } else {
        send({ value });
      }
    },
    cancel() {
      selection++;
      change++;
    },
  };
}
