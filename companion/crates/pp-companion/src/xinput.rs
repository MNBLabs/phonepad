//! What Windows itself says a pad is doing, read back the way a game reads it.
//!
//! The rest of the window shows what the phone sent. This is the other end of
//! the wire: if the two agree, everything between the phone and the game works,
//! and whatever is wrong is in the game.

use pp_protocol::{buttons, ControllerState};
use windows::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};

/// `None` if nothing is plugged into that slot.
pub fn read(slot: u32) -> Option<ControllerState> {
    let mut s = XINPUT_STATE::default();
    if unsafe { XInputGetState(slot, &mut s) } != 0 {
        return None;
    }
    let g = s.Gamepad;
    Some(ControllerState {
        buttons: g.wButtons.0,
        lx: g.sThumbLX,
        ly: g.sThumbLY,
        rx: g.sThumbRX,
        ry: g.sThumbRY,
        lt: g.bLeftTrigger,
        rt: g.bRightTrigger,
    })
}

/// Whether both ends agree. `XInputGetState` never reports the Xbox button, to
/// games or to us, so it is left out.
pub fn agrees(sent: &ControllerState, seen: &ControllerState) -> bool {
    let without = |s: &ControllerState| ControllerState {
        buttons: s.buttons & !buttons::GUIDE,
        ..*s
    };
    without(sent) == without(seen)
}
