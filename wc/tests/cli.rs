//! End-to-end tests: one per challenge step, run against the real binary.

use std::io::Write;
use std::process::{Command, Stdio};

const FIXTURE: &str = "tests/fixtures/test.txt";

fn ccwc(args: &[&str], stdin: Option<&[u8]>) -> String {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ccwc"));
    cmd.args(args).env("LC_ALL", "en_US.UTF-8").stdout(Stdio::piped());
    if stdin.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let mut child = cmd.spawn().expect("run ccwc");
    if let Some(data) = stdin {
        child.stdin.take().unwrap().write_all(data).unwrap();
    }
    let out = child.wait_with_output().unwrap();
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn step1_bytes() {
    assert_eq!(ccwc(&["-c", FIXTURE], None), format!("342190 {FIXTURE}\n"));
}

#[test]
fn step2_lines() {
    assert_eq!(ccwc(&["-l", FIXTURE], None), format!("7145 {FIXTURE}\n"));
}

#[test]
fn step3_words() {
    assert_eq!(ccwc(&["-w", FIXTURE], None), format!("58164 {FIXTURE}\n"));
}

#[test]
fn step4_chars() {
    assert_eq!(ccwc(&["-m", FIXTURE], None), format!("339292 {FIXTURE}\n"));
}

#[test]
fn step5_default() {
    assert_eq!(
        ccwc(&[FIXTURE], None),
        format!("  7145  58164 342190 {FIXTURE}\n")
    );
}

#[test]
fn final_step_stdin() {
    let data = std::fs::read(FIXTURE).unwrap();
    assert_eq!(ccwc(&["-l"], Some(&data)), "7145\n");
}
