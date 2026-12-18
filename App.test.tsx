import { open, test } from "nsh/test";

test("renders the document name and render format from Rust", async () => {
  const app = await open("./App.tsx");
  await app.waitFor("Untitled · Rgba8Unorm");
});
