import { expect, test } from "nsh/test";
import { Logging, loggingError, type LoggingBackend } from "nsh-logging";

test("a target without a file sink rejects with the not available code", async () => {
  const noSink: LoggingBackend = {
    append: () => Promise.reject(loggingError("ERR_LOGGING_NOT_AVAILABLE")),
    flush: () => Promise.reject(loggingError("ERR_LOGGING_NOT_AVAILABLE")),
    removeAll: () => Promise.reject(loggingError("ERR_LOGGING_NOT_AVAILABLE")),
    files: () => Promise.reject(loggingError("ERR_LOGGING_NOT_AVAILABLE")),
  };
  const logger = new Logging({ backend: noSink });

  await expect(logger.info("nowhere to write")).rejects.toMatchObject({
    code: "ERR_LOGGING_NOT_AVAILABLE",
  });
  await expect(logger.clean()).rejects.toMatchObject({ code: "ERR_LOGGING_NOT_AVAILABLE" });
  await expect(logger.flush()).rejects.toMatchObject({ code: "ERR_LOGGING_NOT_AVAILABLE" });

  expect(await logger.logs()).toEqual([]);
});
