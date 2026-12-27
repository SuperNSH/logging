import { expect, test } from "nsh/test";
import { Logging, type LoggingBackend, type LoggingOptions } from "nsh-logging";
import { memoryBackend } from "nsh-logging/memory";

test("files, directory and read answer from the backend", async () => {
  const backend = memoryBackend({ files: [{ name: "log", size: 12, modifiedMs: 1 }] });
  backend.setContent("log", "info 1 kept\n");
  const logger = new Logging({ backend });

  expect((await logger.files()).map((file) => file.name)).toEqual(["log"]);
  expect(await logger.directory()).toBe("memory");
  expect(await logger.read("log")).toBe("info 1 kept\n");
  expect(await logger.legacyDirectory()).toBeNull();
  await expect(logger.read("log.9")).rejects.toMatchObject({ code: "ERR_LOGGING_NOT_FOUND" });
  for (const name of ["../log", "a/b", "a\\b", "", ".."]) {
    await expect(logger.read(name)).rejects.toMatchObject({ code: "ERR_LOGGING_INVALID_ARGUMENT" });
  }
});

test("a backend without the optional calls says so", async () => {
  const bare: LoggingBackend = {
    append: async () => undefined,
    flush: async () => undefined,
    removeAll: async () => undefined,
    files: async () => [],
  };
  const logger = new Logging({ backend: bare });

  await expect(logger.directory()).rejects.toMatchObject({ code: "ERR_LOGGING_NOT_AVAILABLE" });
  await expect(logger.read("log")).rejects.toMatchObject({ code: "ERR_LOGGING_NOT_AVAILABLE" });
  expect(await logger.legacyDirectory()).toBeNull();
});

test("limits that are not whole positive numbers are refused", async () => {
  const refused: LoggingOptions[] = [
    { maxAgeMs: 0 },
    { maxFileSizeBytes: 1.5 },
    { maxTotalSizeBytes: Number.NaN },
    { writeTimeoutMs: -1 },
    { fileBaseName: "a/b" },
    { fileBaseName: ".." },
  ];
  for (const options of refused) {
    const logger = new Logging({ backend: memoryBackend(), ...options });
    await expect(logger.files()).rejects.toMatchObject({ code: "ERR_LOGGING_INVALID_ARGUMENT" });
  }
});

test("the rust backend reads its own file back and keeps the files of another name", async () => {
  const directory = `nsh-logging-api-test-${Date.now()}`;
  const app = new Logging({ directory, fileBaseName: "app", rotation: "never", osLog: true });
  const audit = new Logging({ directory, fileBaseName: "audit", rotation: "never" });

  await audit.info("audit trail");
  await app.info("password=hunter2");
  await app.flush();

  expect((await app.files()).map((file) => file.name)).toEqual(["app"]);
  const text = await app.read("app");
  expect(text).toContain("password=[REDACTED]");
  expect(text).not.toContain("hunter2");
  expect(await app.directory()).toContain(directory);
  await expect(app.read("audit")).rejects.toMatchObject({ code: "ERR_LOGGING_INVALID_ARGUMENT" });

  await app.clean();
  expect(await app.files()).toEqual([]);
  expect(await audit.read("audit")).toContain("audit trail");
  await audit.clean();
});
