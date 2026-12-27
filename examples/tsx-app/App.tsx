import { mount, signal, Text, View } from "nsh";
import { type Level, type LogEntry, Logging, LoggingError } from "nsh-logging";
import { memoryBackend } from "nsh-logging/memory";

const memory = new Logging({ backend: memoryBackend() });
const filtered = new Logging({ backend: memoryBackend(), level: "warning" });
const files = new Logging();
const invalid = new Logging({ backend: memoryBackend(), writeTimeoutMs: 0 });

const entries = signal<LogEntry[]>([]);
const filterStatus = signal("nothing written yet");
const tripStatus = signal("not run yet");
const fileStatus = signal("nothing written yet");
const invalidStatus = signal("nothing written yet");

function codeOf(error: unknown): string {
  return error instanceof LoggingError ? error.code : "unknown error";
}

async function refresh(): Promise<void> {
  entries.set((await memory.logs()).reverse());
}

function write(level: Level, message: string): void {
  memory.log(message, level).then(refresh);
}

function writeException(): void {
  try {
    throw new Error("the demo threw on purpose");
  } catch (error) {
    const thrown = error instanceof Error ? error : new Error(String(error));
    memory.logException(thrown.message, thrown.stack).then(refresh);
  }
}

async function writeFiltered(level: "debug" | "warning"): Promise<void> {
  const before = (await filtered.logs()).length;
  await filtered.log(`the ${level} line`, level);
  const after = (await filtered.logs()).length;
  filterStatus.set(after > before ? `kept: ${after} entries` : "debug dropped by the warning filter");
}

async function writeFile(): Promise<void> {
  try {
    await files.info("written through the Rust crate");
    const onDisk = await files.logs();
    fileStatus.set(`the files hold ${onDisk.length} ${onDisk.length === 1 ? "entry" : "entries"}`);
  } catch (error) {
    fileStatus.set(codeOf(error));
  }
}

async function flushFiles(): Promise<void> {
  try {
    await files.flush();
    fileStatus.set("the files are flushed");
  } catch (error) {
    fileStatus.set(codeOf(error));
  }
}

async function roundTrip(): Promise<void> {
  try {
    const trip = new Logging({ fileBaseName: "trip", osLog: true });
    await trip.clean();
    await trip.info("before the clean");
    await trip.clean();
    await trip.error("nsh-logging-app-marker password=hunter2");
    await trip.flush();
    const stored = await trip.files();
    const text = (await Promise.all(stored.map((file) => trip.read(file.name)))).join("");
    const kept = text.includes("nsh-logging-app-marker password=[REDACTED]") && !text.includes("before the clean");
    const directory = await trip.directory();
    tripStatus.set(stored.length === 1 && kept ? `round trip ok in ${directory}` : `round trip failed: ${stored.length} files`);
  } catch (error) {
    tripStatus.set(`round trip failed: ${codeOf(error)}`);
  }
}

function writeInvalid(): void {
  invalid.info("never written").then(
    () => invalidStatus.set("written, which the options forbid"),
    (error: unknown) => invalidStatus.set(codeOf(error)),
  );
}

function App() {
  return (
    <View class="flex-1 gap-4 p-4">
      <Text testID="title" class="text-foreground">nsh-logging</Text>

      <View class="gap-2">
        <Text class="text-foreground">A logger in memory: levels, an exception, redaction, read-back and clean.</Text>
        <View class="flex-row gap-2">
          <Text testID="write-debug" role="button" onPress={() => write("debug", "a debug line")} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            debug
          </Text>
          <Text testID="write-info" role="button" onPress={() => write("info", "an info line")} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            info
          </Text>
          <Text testID="write-warning" role="button" onPress={() => write("warning", "a warning line")} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            warning
          </Text>
          <Text testID="write-error" role="button" onPress={() => write("error", "an error line")} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            error
          </Text>
        </View>
        <View class="flex-row gap-2">
          <Text testID="write-secret" role="button" onPress={() => write("info", "login failed password=hunter2 token=cafe1234")} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            write a secret
          </Text>
          <Text testID="write-exception" role="button" onPress={writeException} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            throw and log
          </Text>
          <Text testID="clean" role="button" onPress={() => memory.clean().then(refresh)} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            clean
          </Text>
        </View>
        <View testID="history" class="gap-1">
          {entries().length === 0 ? (
            <Text testID="empty" class="text-muted-foreground">No entries yet</Text>
          ) : (
            <Each of={entries()} key={(entry) => `${entry.timeMs} ${entry.message}`}>
              {(entry, index) => (
                <Text testID={`entry-${index()}`} class="text-foreground">{`${entry().level} ${entry().message}`}</Text>
              )}
            </Each>
          )}
        </View>
      </View>

      <View class="gap-2">
        <Text class="text-foreground">A logger built with level warning: a write below it is dropped, not an error.</Text>
        <View class="flex-row gap-2">
          <Text testID="write-filter-debug" role="button" onPress={() => writeFiltered("debug")} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            debug through it
          </Text>
          <Text testID="write-filter-warning" role="button" onPress={() => writeFiltered("warning")} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            warning through it
          </Text>
        </View>
        <Text testID="filter-status" class="text-muted-foreground">{filterStatus()}</Text>
      </View>

      <View class="gap-2">
        <Text class="text-foreground">A logger on the Rust crate's files; where no file sink exists it answers with a code.</Text>
        <View class="flex-row gap-2">
          <Text testID="write-file" role="button" onPress={writeFile} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            write to the files
          </Text>
          <Text testID="flush-file" role="button" onPress={flushFiles} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            flush
          </Text>
        </View>
        <Text testID="file-status" class="text-muted-foreground">{fileStatus()}</Text>
        <View class="flex-row gap-2">
          <Text testID="round-trip" role="button" onPress={roundTrip} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            write, clean, write, read
          </Text>
        </View>
        <Text testID="trip-status" class="text-muted-foreground">{tripStatus()}</Text>
      </View>

      <View class="gap-2">
        <Text class="text-foreground">A logger built with a zero timeout: its options are invalid, so every write answers with a code.</Text>
        <View class="flex-row gap-2">
          <Text testID="write-invalid" role="button" onPress={writeInvalid} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
            write through it
          </Text>
        </View>
        <Text testID="invalid-status" class="text-muted-foreground">{invalidStatus()}</Text>
      </View>
    </View>
  );
}

mount(App);
