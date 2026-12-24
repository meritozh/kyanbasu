import { cleanup, signal } from "nsh";

const focused = signal<object | undefined>(undefined);
export const textInputFocused = () => !!focused();

// A late blur or unmount must not clear another field's focus.
export function inputFocus() {
  const owner = {};
  const blur = () => {
    if (focused() === owner) focused.set(undefined);
  };
  cleanup(blur);
  return { focus: () => focused.set(owner), blur };
}
