use std::sync::OnceLock;
use std::time::SystemTime;

use nsh_core::prelude::*;
use nsh_engine::{Clock, EngineConfig, Root};
use nsh_logging::{FakeBackend, Logging, LoggingOptions};
use nsh_testing::Headless;

static LOGGING: OnceLock<Logging> = OnceLock::new();

#[component]
pub fn TestApp() -> impl IntoElement {
    rust_app::screen(
        LOGGING
            .get()
            .expect("the test sets the logger first")
            .clone(),
    )
}

#[tokio::test]
async fn writing_reaches_the_fake_backend() -> Result<(), String> {
    let backend = FakeBackend::new();
    let logging = Logging::with_backend(backend.clone(), &LoggingOptions::default())
        .await
        .map_err(|error| error.code().to_owned())?;
    LOGGING
        .set(logging)
        .map_err(|_| "the test set the logger twice".to_owned())?;

    let config = EngineConfig {
        clock: Clock::manual(SystemTime::UNIX_EPOCH),
        ..EngineConfig::new(Root::of::<TestApp>())
    };
    let mut app =
        Headless::start(config).map_err(|error| format!("the engine did not start: {error}"))?;
    app.wait_for("nothing written yet")?;

    app.press("id:write")?;
    app.wait_for("wrote and read back 1 entry")?;

    let lines = backend.lines();
    assert_eq!(lines.len(), 1);
    assert!(lines[0].ends_with("written from the Rust example"));
    assert_eq!(backend.appends(), 1);
    Ok(())
}
