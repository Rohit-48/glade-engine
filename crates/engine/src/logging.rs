//! The log, and telling the player why a game stopped.

use std::path::Path;

/// A packaged game has no console, so there the log goes to a file next to the saved games.
pub fn start(folder: &Path, name: &str) {
    // RUST_LOG overrides this. wgpu's own info messages are too chatty for normal use.
    let mut log = env_logger::Builder::from_env(
        env_logger::Env::default().default_filter_or("info,wgpu_core=warn,wgpu_hal=warn,naga=warn"),
    );
    if cfg!(not(debug_assertions)) {
        let file = std::fs::create_dir_all(folder)
            .and_then(|()| std::fs::File::create(folder.join(format!("{name}.log"))));
        // Without a log file the game still works.
        if let Ok(file) = file {
            log.target(env_logger::Target::Pipe(Box::new(file)));
        }
    }
    log.init();
    if cfg!(not(debug_assertions)) {
        let name = name.to_owned();
        std::panic::set_hook(Box::new(move |info| {
            log::error!("{info}");
            let message = format!("{name} stopped because of a mistake in it.\n\n{info}");
            show_failure(&name, &message);
        }));
    }
}

/// Tells someone who double-clicked a packaged game why nothing happened.
pub fn show_failure(title: &str, message: &str) {
    if cfg!(debug_assertions) || std::env::args().len() > 1 {
        return;
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (text, title) = (wide(message), wide(title));
        // SAFETY: both texts end with a zero and outlive the call, and no parent window is passed.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_ICONERROR,
            );
        }
    }
    #[cfg(not(windows))]
    eprintln!("{title}: {message}");
}
