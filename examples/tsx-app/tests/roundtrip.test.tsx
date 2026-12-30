import { expect, open, test } from "nsh/test";

test("files round-trip: clean, concurrent writers, rolls, caps and redaction", async () => {
  const app = await open("../RoundTrip.tsx");
  await app.press("id:round-trip");
  await app.waitUntil(() => app.texts().some((text) => text.startsWith("round trip")));
  const status = app.texts().find((text) => text.startsWith("round trip"));
  expect(status).toContain("round trip ok");
});
