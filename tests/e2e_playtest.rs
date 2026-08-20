use std::process::Command;

#[test]
fn two_process_playtest_completes_an_acknowledged_round() {
    let output = Command::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/scripts/e2e-playtest.sh"
    ))
    .env(
        "FOURCON_PLAYTEST_BIN",
        env!("CARGO_BIN_EXE_fourcon-playtest-peer"),
    )
    .output()
    .expect("run two-process playtest coordinator");

    assert!(
        output.status.success(),
        "playtest failed\nstdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(
        stdout.contains("PLAYTEST PASS"),
        "unexpected output: {stdout}"
    );
    assert!(
        stdout.contains("winner=red moves=7"),
        "unexpected output: {stdout}"
    );
}
