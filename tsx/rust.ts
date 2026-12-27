import { NativeLogging, type NativeLoggingOptions } from "nsh-logging/native";
import { type FileStat, type LogEntry, type LoggingBackend } from "./backend";
import { asLoggingError, loggingError } from "./errors";
import { areValidOptions, type LoggingOptions } from "./options";

export function rustBackend(options: LoggingOptions = {}): LoggingBackend {
  return new RustBackend(options);
}

function nativeOptions(options: LoggingOptions): NativeLoggingOptions {
  const result: NativeLoggingOptions = {};
  if (options.level !== undefined) result.level = options.level;
  if (options.directory !== undefined) result.directory = options.directory;
  if (options.fileBaseName !== undefined) result.fileBaseName = options.fileBaseName;
  if (options.rotation !== undefined) result.rotation = options.rotation;
  if (options.maxFileSizeBytes !== undefined) result.maxFileSizeBytes = options.maxFileSizeBytes;
  if (options.maxTotalSizeBytes !== undefined) result.maxTotalSizeBytes = options.maxTotalSizeBytes;
  if (options.maxAgeMs !== undefined) result.maxAgeMs = options.maxAgeMs;
  if (options.redact !== undefined) result.redact = options.redact;
  if (options.writeTimeoutMs !== undefined) result.writeTimeoutMs = options.writeTimeoutMs;
  if (options.osLog !== undefined) result.osLog = options.osLog;
  return result;
}

class RustBackend implements LoggingBackend {
  private readonly native: NativeLogging | null;

  constructor(options: LoggingOptions) {
    this.native = areValidOptions(options) ? new NativeLogging(nativeOptions(options)) : null;
  }

  append(entry: LogEntry): Promise<void> {
    return this.settle((native) => native.append(entry.timeMs, entry.level, entry.message));
  }

  flush(): Promise<void> {
    return this.settle((native) => native.flush());
  }

  removeAll(names: string[]): Promise<void> {
    return this.settle((native) => native.removeAll(names));
  }

  files(): Promise<FileStat[]> {
    return this.settle((native) => native.files());
  }

  directory(): Promise<string> {
    return this.settle((native) => native.directory());
  }

  read(name: string): Promise<string> {
    return this.settle((native) => native.read(name));
  }

  legacyDirectory(): Promise<string | null> {
    return this.settle(async (native) => (await native.legacyDirectory()) ?? null);
  }

  private async settle<T>(operation: (native: NativeLogging) => Promise<T>): Promise<T> {
    if (this.native === null) throw loggingError("ERR_LOGGING_INVALID_ARGUMENT");
    try {
      return await operation(this.native);
    } catch (error: unknown) {
      throw asLoggingError(error);
    }
  }
}
