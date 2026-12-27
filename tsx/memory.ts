import { type FileStat, type LogEntry, type LoggingBackend } from "./backend";
import { loggingError, type LoggingErrorCode } from "./errors";

export interface MemoryLoggingConfig {
  files?: FileStat[];
}

export interface MemoryLogging extends LoggingBackend {
  failNextAppend(code: LoggingErrorCode): void;
  failNextFlush(code: LoggingErrorCode): void;
  failNextRemove(code: LoggingErrorCode): void;
  failNextFiles(code: LoggingErrorCode): void;
  setFiles(files: FileStat[]): void;
  setContent(name: string, content: string): void;
  directory(): Promise<string>;
  read(name: string): Promise<string>;
  legacyDirectory(): Promise<string | null>;
  lines(): string[];
  removed(): string[];
  appends(): number;
  flushes(): number;
  removes(): number;
  filesReads(): number;
}

function formatLine(entry: LogEntry): string {
  return `${entry.level} ${entry.timeMs} ${entry.message}`;
}

export function memoryBackend(config: MemoryLoggingConfig = {}): MemoryLogging {
  let files = (config.files ?? []).map((file) => ({ ...file }));
  let lines: string[] = [];
  let removed: string[] = [];
  let nextAppendError: LoggingErrorCode | null = null;
  let nextFlushError: LoggingErrorCode | null = null;
  let nextRemoveError: LoggingErrorCode | null = null;
  let nextFilesError: LoggingErrorCode | null = null;
  let appendCount = 0;
  let flushCount = 0;
  let removeCount = 0;
  let filesCount = 0;
  const contents = new Map<string, string>();

  return {
    append: async (entry: LogEntry) => {
      if (nextAppendError !== null) {
        const code = nextAppendError;
        nextAppendError = null;
        throw loggingError(code);
      }
      lines.push(formatLine(entry));
      appendCount += 1;
    },
    flush: async () => {
      const code = nextFlushError;
      nextFlushError = null;
      flushCount += 1;
      if (code !== null) throw loggingError(code);
    },
    removeAll: async (names: string[]) => {
      if (nextRemoveError !== null) {
        const code = nextRemoveError;
        nextRemoveError = null;
        throw loggingError(code);
      }
      removed.push(...names);
      removeCount += 1;
    },
    files: async () => {
      if (nextFilesError !== null) {
        const code = nextFilesError;
        nextFilesError = null;
        throw loggingError(code);
      }
      filesCount += 1;
      return files.map((file) => ({ ...file }));
    },
    directory: async () => "memory",
    read: async (name) => {
      const content = contents.get(name);
      if (content === undefined) throw loggingError("ERR_LOGGING_NOT_FOUND");
      return content;
    },
    legacyDirectory: async () => null,
    setContent: (name, content) => {
      contents.set(name, content);
    },
    failNextAppend: (code) => {
      nextAppendError = code;
    },
    failNextFlush: (code) => {
      nextFlushError = code;
    },
    failNextRemove: (code) => {
      nextRemoveError = code;
    },
    failNextFiles: (code) => {
      nextFilesError = code;
    },
    setFiles: (next) => {
      files = next.map((file) => ({ ...file }));
    },
    lines: () => [...lines],
    removed: () => [...removed],
    appends: () => appendCount,
    flushes: () => flushCount,
    removes: () => removeCount,
    filesReads: () => filesCount,
  };
}
