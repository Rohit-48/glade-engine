use std::process::ExitCode;

fn main() -> ExitCode {
    // RUST_LOG overrides this. wgpu's own info messages are too chatty for normal use.
    env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"),
    )
    .init();

    match glade::app::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}
