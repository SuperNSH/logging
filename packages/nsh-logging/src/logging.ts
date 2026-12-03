import { type LogEntry, type LoggingBackend } from "./backend";
import { asLoggingError, loggingError, type LoggingError } from "./errors";
import type { Level, LoggingOptions } from "./options";
import { redact } from "./redact";
import { rustBackend } from "./rust";

const HISTORY_LIMIT = 1000;

const LEVELS: readonly Level[] = ["debug", "info", "warning", "error"];

const DEFAULT_REDACT: readonly string[] = ["token", "password", "secret", "authorization", "email", "phone"];

export interface LoggingConfig extends LoggingOptions {
  backend?: LoggingBackend;
}

export class Logging {
  private readonly backend: LoggingBackend;
  private readonly level: Level;
  private readonly redactFields: string[];
  private readonly maxTotalSizeBytes?: number;
  private readonly maxAgeMs?: number;
  private readonly writeTimeoutMs?: number;
  private readonly history: LogEntry[] = [];
  private queue: Promise<unknown> = Promise.resolve();
  private readonly invalid: LoggingError | null;

  constructor(config: LoggingConfig = {}) {
    this.level = config.level ?? "debug";
    this.redactFields = config.redact !== undefined ? [...config.redact] : [...DEFAULT_REDACT];
    this.maxTotalSizeBytes = config.maxTotalSizeBytes;
    this.maxAgeMs = config.maxAgeMs;
    this.writeTimeoutMs = config.writeTimeoutMs;
    this.invalid = invalidOptions(config);
    this.backend = config.backend ?? rustBackend(config);
  }

  log(message: string, level: Level): Promise<void> {
    if (this.invalid !== null) return Promise.reject(this.invalid);
    if (!LEVELS.includes(level)) return Promise.reject(loggingError("ERR_LOGGING_INVALID_ARGUMENT"));
    if (LEVELS.indexOf(level) < LEVELS.indexOf(this.level)) return Promise.resolve();
    const entry: LogEntry = { timeMs: Date.now(), level, message: redact(message, this.redactFields) };
    return this.write(entry);
  }

  debug(message: string): Promise<void> {
    return this.log(message, "debug");
  }

  info(message: string): Promise<void> {
    return this.log(message, "info");
  }

  warning(message: string): Promise<void> {
    return this.log(message, "warning");
  }

  error(message: string): Promise<void> {
    return this.log(message, "error");
  }

  logException(error: string, stack?: string): Promise<void> {
    return this.log(stack === undefined ? error : `${error}\n${stack}`, "error");
  }

  logs(): Promise<LogEntry[]> {
    if (this.invalid !== null) return Promise.reject(this.invalid);
    return Promise.resolve(this.history.map((entry) => ({ ...entry })));
  }

  clean(): Promise<void> {
    if (this.invalid !== null) return Promise.reject(this.invalid);
    return this.enqueue(async () => {
      const names = (await this.backend.files()).map((file) => file.name);
      await this.backend.removeAll(names);
      this.history.length = 0;
    });
  }

  flush(): Promise<void> {
    if (this.invalid !== null) return Promise.reject(this.invalid);
    return this.enqueue(() => this.backend.flush());
  }

  private write(entry: LogEntry): Promise<void> {
    return this.enqueue(async () => {
      await this.backend.append(entry);
      this.history.push(entry);
      while (this.history.length > HISTORY_LIMIT) this.history.shift();
      await this.enforceCaps();
    }, this.writeTimeoutMs);
  }

  private enqueue<T>(operation: () => Promise<T>, limitMs?: number): Promise<T> {
    const run = async (): Promise<T> => {
      if (limitMs === undefined) {
        try {
          return await operation();
        } catch (error: unknown) {
          throw asLoggingError(error);
        }
      }
      return new Promise<T>((resolve, reject) => {
        const timer = setTimeout(() => reject(loggingError("ERR_LOGGING_TIMEOUT")), limitMs);
        Promise.resolve(operation()).then(
          (value) => {
            clearTimeout(timer);
            resolve(value);
          },
          (error: unknown) => {
            clearTimeout(timer);
            reject(asLoggingError(error));
          },
        );
      });
    };
    const settled = this.queue.then(run, run);
    this.queue = settled.then(
      () => undefined,
      () => undefined,
    );
    return settled;
  }

  private async enforceCaps(): Promise<void> {
    if (this.maxTotalSizeBytes === undefined && this.maxAgeMs === undefined) return;
    const files = await this.backend.files();
    files.sort((a, b) => a.modifiedMs - b.modifiedMs || compareNames(a.name, b.name));
    let total = files.reduce((sum, file) => sum + file.size, 0);
    const doomed: string[] = [];
    for (const file of files) {
      const over = this.maxTotalSizeBytes !== undefined && total > this.maxTotalSizeBytes;
      const expired = this.maxAgeMs !== undefined && Date.now() - file.modifiedMs > this.maxAgeMs;
      if (!over && !expired) break;
      total -= file.size;
      doomed.push(file.name);
    }
    if (doomed.length > 0) await this.backend.removeAll(doomed);
  }
}

function compareNames(left: string, right: string): number {
  return left < right ? -1 : left > right ? 1 : 0;
}

function invalidOptions(options: LoggingOptions): LoggingError | null {
  const numbers = [options.maxFileSizeBytes, options.maxTotalSizeBytes, options.writeTimeoutMs];
  if (numbers.some((value) => value !== undefined && !(value > 0))) {
    return loggingError("ERR_LOGGING_INVALID_ARGUMENT");
  }
  if ((options.fileBaseName ?? "log").trim() === "") {
    return loggingError("ERR_LOGGING_INVALID_ARGUMENT");
  }
  return null;
}
