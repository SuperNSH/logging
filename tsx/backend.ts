import type { Level } from "./options";

export interface LogEntry {
  timeMs: number;
  level: Level;
  message: string;
}

export interface FileStat {
  name: string;
  size: number;
  modifiedMs: number;
}

export interface LoggingBackend {
  append(entry: LogEntry): Promise<void>;
  flush(): Promise<void>;
  removeAll(names: string[]): Promise<void>;
  files(): Promise<FileStat[]>;
  directory?(): Promise<string>;
  read?(name: string): Promise<string>;
  legacyDirectory?(): Promise<string | null>;
}
