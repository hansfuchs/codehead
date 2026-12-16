use super::*;

#[test]
fn motion_off_holds_the_first_frame() {
    assert_eq!(frame_if(true, 450, 150), 3);
    assert_eq!(frame_if(false, 450, 150), 0);
}
