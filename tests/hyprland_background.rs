// SPDX-License-Identifier: MIT

#[test]
fn hyprland_background_mode_never_focuses_the_target() {
    // Run under a GNOME host session environment so inherited XDG_SESSION_DESKTOP
    // and DESKTOP_SESSION values cannot break the Hyprland fixture (#639).
    let status = std::process::Command::new("/usr/bin/python3")
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/scripts/hyprland_background_test.py"
        ))
        .arg(env!("CARGO_BIN_EXE_computer-use-linux"))
        .env("XDG_CURRENT_DESKTOP", "GNOME")
        .env("XDG_SESSION_DESKTOP", "gnome")
        .env("DESKTOP_SESSION", "gnome")
        .status()
        .expect("run private Hyprland background fixture");
    assert!(status.success());
}
