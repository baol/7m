//! What iOS says of the sound, for the touch menu's Sound row. The game sets no audio session
//! category, and the default one is silenced by silent mode (Apple, "soloAmbient").

use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{msg_send, sel};

/// Whether the audio session says that its output is muted (`isOutputMuted`, iOS 26; before that, and
/// without a session, no). Apple describes it beside the app's own mute, which the game does not set:
/// whether it follows silent mode is not checked. So what it says goes to the log.
///
/// (Looked up by name: the framework is in the game through the sound library.)
pub fn output_muted() -> bool {
    let muted = ask();
    eprintln!(
        "7m: iOS says the sound output is muted: {}",
        match muted {
            Some(true) => "yes",
            Some(false) => "no",
            None => "cannot tell",
        }
    );
    muted.unwrap_or(false)
}

fn ask() -> Option<bool> {
    let class = AnyClass::get(c"AVAudioSession")?;
    // SAFETY: `+[AVAudioSession sharedInstance]` takes nothing and gives the app's one session.
    let session: Option<Retained<AnyObject>> = unsafe { msg_send![class, sharedInstance] };
    let session = session?;
    // SAFETY: every object of the class is an NSObject, which answers `respondsToSelector:`; the
    // getter is called only where it is there, takes nothing and gives a BOOL.
    unsafe {
        let there: bool = msg_send![&*session, respondsToSelector: sel!(isOutputMuted)];
        there.then(|| msg_send![&*session, isOutputMuted])
    }
}
