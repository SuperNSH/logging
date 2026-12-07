use nsh_base::theme;
use nsh_core::element::desktop::window;
use nsh_core::prelude::*;
use nsh_logging::{Logging, LoggingOptions};

#[native_module("rust-app/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
pub fn App() -> impl IntoElement {
    window().id("main").content(|| {
        let logging = stored(None::<Logging>);
        let ready = signal(false);
        let failure = signal(String::new());
        let opening = stored(None::<Spawned<()>>);
        let started = stored(false);
        if !started.get() {
            started.replace(true);
            opening.replace(Some(spawn(async move {
                match Logging::new(&LoggingOptions::default()).await {
                    Ok(logger) => {
                        logging.replace(Some(logger));
                        ready.set(true);
                    }
                    Err(error) => failure.set(error.code().to_owned()),
                }
            })));
        }
        view().flex_1().child(
            when(ready, move || {
                screen(
                    logging
                        .get()
                        .expect("the logger is ready before the screen shows"),
                )
            })
            .otherwise(move || {
                view()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .bg(move || theme().background)
                    .text_color(move || theme().foreground)
                    .child(text("nsh-logging"))
                    .child(text(move || {
                        let message = failure.get();
                        if message.is_empty() {
                            "opening the log files".to_owned()
                        } else {
                            message
                        }
                    }))
            }),
        )
    })
}

pub fn screen(logging: Logging) -> impl IntoElement {
    let owner = Owner::current();
    let status = signal("nothing written yet".to_owned());
    let task = stored(None::<Spawned<()>>);
    let write = {
        let logging = logging.clone();
        move || {
            let logging = logging.clone();
            let running = owner.run(|| {
                spawn(async move {
                    match logging.info("written from the Rust example").await {
                        Ok(()) => match logging.logs().await {
                            Ok(entries) => status.set(if entries.len() == 1 {
                                "wrote and read back 1 entry".to_owned()
                            } else {
                                format!("wrote and read back {} entries", entries.len())
                            }),
                            Err(error) => status.set(error.code().to_owned()),
                        },
                        Err(error) => status.set(error.code().to_owned()),
                    }
                })
            });
            drop(task.replace(Some(running)));
        }
    };
    view()
        .flex_1()
        .items_center()
        .justify_center()
        .gap_6()
        .bg(move || theme().background)
        .text_color(move || theme().foreground)
        .child(text("nsh-logging"))
        .child(text(move || status.get()))
        .child(
            view()
                .test_id("write")
                .role(AccessibilityRole::Button)
                .label("Write")
                .on_press(write)
                .child(text("Write")),
        )
}
