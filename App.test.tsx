import { open, test } from "nsh/test";

test("mounts the canvas with the session document name", async () => {
  const app = await open("./App.tsx");
  await app.waitFor("Untitled");
  const canvas = app.layout("id:canvas");
  if (!canvas || canvas.hidden || canvas.width <= 0 || canvas.height <= 0) {
    throw new Error("Canvas needs a visible drawing area");
  }
});
