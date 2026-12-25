// Compile the public film macro without starting a production job.
#[allow(dead_code)]
mod workflow;

// Keep the exact init scaffold type-checked against the public API.
#[allow(dead_code)]
#[path = "../examples/native/main.rs"]
mod scaffold;
