---
title: Basic Log Screen
summary: Write a line, show the history and clear it.
---

## A small screen

This uses `memoryBackend`, so it runs anywhere, including the web. Remove the `backend` option to write real files.

```tsx
import { mount, signal, Text, View } from "nsh";
import { type LogEntry, Logging } from "nsh-logging";
import { memoryBackend } from "nsh-logging/memory";

const logger = new Logging({ backend: memoryBackend() });
const entries = signal<LogEntry[]>([]);

async function refresh(): Promise<void> {
  entries.set((await logger.logs()).reverse());
}

function App() {
  return (
    <View class="flex-1 gap-3 p-4">
      <Text role="button" onPress={() => logger.info("login password=hunter2").then(refresh)} class="rounded-(--radius) bg-muted px-3 py-2">
        Write
      </Text>
      <Text role="button" onPress={() => logger.clean().then(refresh)} class="rounded-(--radius) bg-muted px-3 py-2">
        Clear
      </Text>
      <Text class="text-foreground">{entries().map((entry) => `${entry.level} ${entry.message}`).join("\n")}</Text>
    </View>
  );
}

mount(App);
```

The full demo is in [examples/demo](https://github.com/SuperNSH/logging/blob/master/examples/demo/App.tsx), and a Rust app is in [examples/rust-app](https://github.com/SuperNSH/logging/blob/master/examples/rust-app/src/lib.rs).
