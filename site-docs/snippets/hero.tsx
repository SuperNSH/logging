import { Logging, LoggingError } from "nsh-logging";

const logger = new Logging({
  fileBaseName: "app",
  maxFileSizeBytes: 1_000_000,
  maxTotalSizeBytes: 10_000_000,
});

export async function recordCheckout(orderId: string): Promise<void> {
  try {
    await logger.info(`checkout started order=${orderId}`);
    await logger.flush();
  } catch (error) {
    if (error instanceof LoggingError) console.log(error.code);
  }
}
