import { mount, signal, Text, View } from "nsh";
import { Logging, LoggingError } from "nsh-logging";

const status = signal("not run yet");

async function roundTrip(): Promise<void> {
  try {
    const trip = new Logging({ fileBaseName: "trip", osLog: true });
    await trip.clean();
    await trip.info("before the clean");
    await trip.clean();
    await trip.error("nsh-logging-app-marker password=hunter2");
    const other = new Logging({ fileBaseName: "trip" });
    await Promise.all([0, 1, 2, 3].flatMap((n) => [trip.info(`one-${n};`), other.info(`two-${n};`)]));
    await trip.flush();
    const stored = await trip.files();
    const text = (await Promise.all(stored.map((file) => trip.read(file.name)))).join("");
    const both = [0, 1, 2, 3].every((n) => text.includes(`one-${n};`) && text.includes(`two-${n};`));
    const kept = both && text.includes("nsh-logging-app-marker password=[REDACTED]") && !text.includes("before the clean");
    const directory = await trip.directory();
    status.set(stored.length === 1 && kept ? `round trip ok in ${directory}` : `round trip failed: ${stored.length} files`);
  } catch (error) {
    status.set(`round trip failed: ${error instanceof LoggingError ? error.code : String(error)}`);
  }
}

function RoundTrip() {
  return (
    <View class="flex-1 gap-4 p-4 pt-16">
      <Text testID="round-trip" role="button" onPress={roundTrip} class="rounded-(--radius) bg-muted px-3 py-2 text-foreground">
        write, clean, write, read
      </Text>
      <Text testID="trip-status" class="text-foreground">{status()}</Text>
    </View>
  );
}

mount(RoundTrip);
