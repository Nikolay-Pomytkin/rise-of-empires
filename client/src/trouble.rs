//! What a player is told when the desktop game can't start or can't go on.
//!
//! The game writes why it ends into its log. But a release build has no
//! console on Windows, and neither has a program started from a folder on
//! Linux: there its window just went away, or never came. So the reason also
//! goes into a message box of the system's own, which needs none of the
//! game's graphics or files.
//!
//! A development build runs in a terminal, and macOS shows a report of its
//! own when a program breaks off: neither gets a box.

/// The game was started without the folder of pictures and sounds that
/// belongs beside it.
pub const NO_ASSETS: &str = if cfg!(windows) {
    "Rise of Empires can't find its pictures and sounds.\n\n\
     Has the zip file been unpacked? Right-click it, choose \"Extract All\", and start the game \
     from the folder that makes. The game needs the folder \"assets\" beside it."
} else {
    "Rise of Empires can't find its pictures and sounds.\n\n\
     Unpack the whole download, and start the game from the folder that makes. The game needs \
     the folder \"assets\" beside it."
};

/// There is no graphics card or driver the game can draw with.
const NO_GRAPHICS: &str = if cfg!(windows) {
    "Rise of Empires found no graphics card it can draw with.\n\n\
     It needs DirectX 12 or Vulkan. Windows Update or the maker of your graphics card has the \
     newest driver, which often helps.\n\n\
     The game also runs in a browser: https://rise-of-empires.com/play/"
} else {
    "Rise of Empires found no graphics card it can draw with.\n\n\
     It needs a graphics driver with Vulkan. For Intel and AMD cards that is the package \
     \"mesa-vulkan-drivers\" on Ubuntu, Debian and Fedora, and \"vulkan-intel\" or \
     \"vulkan-radeon\" on Arch. NVIDIA's own driver brings it along.\n\n\
     The game also runs in a browser: https://rise-of-empires.com/play/"
};

/// What to tell the player about a panic that said `message`.
fn explain(message: &str) -> String {
    // The engine's words for finding no card, and for a card that turns the
    // game away.
    let graphics = ["Unable to find a GPU", "RequestDeviceError", "wgpu surface"];
    if graphics.iter().any(|words| message.contains(words)) {
        return NO_GRAPHICS.to_owned();
    }
    format!(
        "Something went wrong, and Rise of Empires has to close.\n\n\
         A match against the computer saves itself every few minutes: look for the quick save \
         under Load Game.\n\n\
         If this happens again, please tell us at \
         https://github.com/Nikolay-Pomytkin/rise-of-empires/issues what you were doing, and \
         this:\n\n{message}"
    )
}

/// What to tell the player when the graphics fail in the middle of a game,
/// with the name of the save their match went into.
pub fn graphics_failed(saved: Option<&str>, campaign: bool) -> String {
    let rest = match saved {
        Some(_) if campaign => {
            "Your battle is saved. Start the game again and choose Continue under Conquest."
                .to_owned()
        }
        Some(save) => format!(
            "Your match is saved: start the game again and choose \"{save}\" under Load Game."
        ),
        None => "Start it again to go on.".to_owned(),
    };
    format!(
        "The graphics stopped working, and Rise of Empires has to close.\n\n{rest}\n\n\
         If this happens again, the newest driver for your graphics card often helps."
    )
}

/// Tell the player about a panic, once it has been written down. The program
/// ends when they have read it.
pub fn tell_of_panic(message: &str) {
    tell(&explain(message));
}

/// Show `text` and wait until the player has closed it.
pub fn tell(text: &str) {
    if cfg!(any(test, debug_assertions)) {
        return;
    }
    // From a thread of its own: a box goes on handing out its thread's
    // messages while it is up, and the game's window mustn't get any in the
    // middle of a panic.
    let text = text.to_owned();
    let shown = std::thread::Builder::new()
        .name("message box".to_owned())
        .spawn(move || show(&text));
    if let Ok(shown) = shown {
        let _ = shown.join();
    }
}

#[cfg(windows)]
fn show(text: &str) {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn MessageBoxW(
            owner: *mut std::ffi::c_void,
            text: *const u16,
            title: *const u16,
            kind: u32,
        ) -> i32;
    }
    /// An error's icon, in front of everything, a full-screen game too.
    const ERROR_IN_FRONT: u32 = 0x10 | 0x1_0000 | 0x4_0000;
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
    let (text, title) = (wide(text), wide("Rise of Empires"));
    // SAFETY: both texts end in a zero and outlive the call, and no window
    // owns the box.
    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            ERROR_IN_FRONT,
        );
    }
}

/// Linux has no message box that is always there, so ask the desktop's own
/// tools: GNOME's, KDE's, then the old one of X11.
#[cfg(target_os = "linux")]
fn show(text: &str) {
    let title = "Rise of Empires";
    let tools: [(&str, &[&str]); 3] = [
        (
            "zenity",
            &[
                "--error",
                "--no-markup",
                "--width=480",
                "--title",
                title,
                "--text",
                text,
            ],
        ),
        ("kdialog", &["--title", title, "--error", text]),
        ("xmessage", &["-center", "-title", title, text]),
    ];
    for (tool, words) in tools {
        let ran = std::process::Command::new(tool)
            .args(words)
            .stdin(std::process::Stdio::null())
            .status();
        if ran.is_ok() {
            return;
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
fn show(_text: &str) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_graphics_card_is_explained_and_not_quoted() {
        let engine = "panicked at renderer/mod.rs:308:43:\nUnable to find a GPU! Make sure you \
                      have installed required drivers!";
        assert_eq!(explain(engine), NO_GRAPHICS);
        let refused = "called `Result::unwrap()` on an `Err` value: RequestDeviceError { .. }";
        assert_eq!(explain(refused), NO_GRAPHICS);
    }

    #[test]
    fn any_other_failure_is_passed_on_in_its_own_words() {
        let told = explain("index out of bounds: the len is 3 but the index is 7");
        assert!(told.contains("index out of bounds: the len is 3 but the index is 7"));
        assert!(told.contains("quick save"));
        assert!(!told.contains("graphics"));
    }

    #[test]
    fn a_match_saved_when_the_graphics_fail_is_named() {
        assert!(graphics_failed(Some("Rescued match"), true).contains("Continue under Conquest"));
        assert!(
            graphics_failed(Some("Rescued match"), false).contains("\"Rescued match\" under Load")
        );
        assert!(!graphics_failed(None, false).contains("saved"));
    }

    /// What finds the engine's words above has to follow when it changes
    /// them.
    #[test]
    fn the_engine_still_says_it_found_no_graphics_card_in_these_words() {
        let lock = include_str!("../../Cargo.lock");
        assert!(
            lock.contains("name = \"bevy_render\"\nversion = \"0.20.1\""),
            "Bevy has changed: see that initialize_renderer in bevy_render still says what \
             `explain` looks for, then name the new version here"
        );
    }
}
