#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    if std::env::args().nth(1).as_deref() == Some("--screen-capture-worker") {
        comfortable_agent_lib::run_screen_capture_worker();
        return;
    }

    comfortable_agent_lib::run();
}
