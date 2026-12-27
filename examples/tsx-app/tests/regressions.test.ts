import { expect, test } from "nsh/test";
import { Logging, redact, type LogEntry } from "nsh-logging";
import { memoryBackend } from "nsh-logging/memory";
import { rustBackend } from "nsh-logging/rust";
import { VECTORS } from "./redaction-vectors";

const DEFAULT_KEYS = ["token", "password", "secret", "authorization", "email", "phone"];

test("every redaction vector holds", () => {
  expect(VECTORS.map(([input]) => redact(input, DEFAULT_KEYS))).toEqual(VECTORS.map(([, expected]) => expected));
});

test("a zero max age is refused", async () => {
  const logger = new Logging({ backend: memoryBackend(), maxAgeMs: 0 });
  await expect(logger.info("no")).rejects.toMatchObject({ code: "ERR_LOGGING_INVALID_ARGUMENT" });
});

test("a pruning failure does not fail the write", async () => {
  const backend = memoryBackend({ files: [{ name: "log.2026-01-01", size: 100, modifiedMs: 0 }] });
  const logger = new Logging({ backend, maxTotalSizeBytes: 10 });
  backend.failNextRemove("ERR_LOGGING_PERMISSION_DENIED");
  await logger.info("on disk already");
  expect(await logger.logs()).toHaveLength(1);
});

test("the rust backend lists its files and removes only the named ones", async () => {
  const backend = rustBackend({ directory: `nsh-logging-regressions-${Date.now()}` });
  const entry: LogEntry = { timeMs: 1234, level: "info", message: "listed" };
  await backend.append(entry);
  await backend.flush();
  expect((await backend.files()).map((file) => file.size > 0)).toEqual([true]);
  await backend.removeAll([]);
  expect(await backend.files()).toHaveLength(1);
});
