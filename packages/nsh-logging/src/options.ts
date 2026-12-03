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
}
