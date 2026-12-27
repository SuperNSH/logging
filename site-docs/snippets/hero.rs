use nsh_logging::{Logging, LoggingError, LoggingOptions};

pub async fn record_checkout(order_id: &str) -> Result<(), LoggingError> {
    let mut options = LoggingOptions::default();
    options.file_base_name = "app".to_owned();
    options.max_file_size_bytes = Some(1_000_000);
    options.max_total_size_bytes = Some(10_000_000);

    let logger = Logging::new(&options).await?;
    logger.info(&format!("checkout started order={order_id}")).await?;
    logger.flush().await
}
