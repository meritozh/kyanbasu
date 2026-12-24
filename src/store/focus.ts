import { cleanup, signal } from "nsh";

const focused = signal<{ inline: boolean } | undefined>(undefined);
export const textInputFocused = () => !!focused();

export const otherInputFocused = () => focused()?.inline === false;

// A late blur or unmount must not clear another field's focus.
export function inputFocus(inline = false) {
  const owner = { inline };
  const blur = () => {
    if (focused() === owner) focused.set(undefined);
  };
  cleanup(blur);
  return { focus: () => focused.set(owner), blur };
}
