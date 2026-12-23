import { open, test } from "nsh/test";

test("transparent IME sink above Canvas receives marked text, input and blur", async () => {
  const app = await open("./ImeProbe.tsx", { platform: "macos", width: 800, height: 500 });
  await app.waitFor("select|true||");
  await app.compose("id:sink", "に");
  await app.waitFor("select|true|に|");
  await app.compose("id:sink", "ni");
  await app.waitFor("select|true|ni|");
  await app.compose("id:sink", "");
  await app.type("id:sink", "你");
  await app.waitFor("select|true||你");
  await app.keyboard.press("tab");
  await app.waitFor("select|false||你");
});

// nsh-testing delivers raw focusable-view key events only on simulated Linux.
test("Canvas captures P after sink blur", async () => {
  const app = await open("./ImeProbe.tsx", { platform: "linux", width: 800, height: 500 });
  await app.type("id:sink", "p");
  await app.waitFor("select|true||p");
  await app.keyboard.press("tab");
  await app.waitFor("select|false||p");
  await app.keyboard.press("p");
  await app.waitFor("pen|false||p");
});
