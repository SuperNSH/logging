export type Level = "debug" | "info" | "warning" | "error";

export type Rotation = "never" | "minutely" | "hourly" | "daily";

export interface LoggingOptions {
  level?: Level;
  directory?: string;
  fileBaseName?: string;
  rotation?: Rotation;
  maxFileSizeBytes?: number;
  maxTotalSizeBytes?: number;
  maxAgeMs?: number;
  redact?: string[];
  writeTimeoutMs?: number;
  osLog?: boolean;
}

export function isSingleName(name: string): boolean {
  return name !== "" && name !== "." && name !== ".." && !/[/\\:\0]/.test(name);
}

export function areValidOptions(options: LoggingOptions): boolean {
  const limits = [options.maxFileSizeBytes, options.maxTotalSizeBytes, options.maxAgeMs, options.writeTimeoutMs];
  if (limits.some((value) => value !== undefined && !(Number.isSafeInteger(value) && value > 0))) {
    return false;
  }
  const name = options.fileBaseName ?? "log";
  return name.trim() !== "" && isSingleName(name);
}
