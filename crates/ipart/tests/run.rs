use std::process::Command;

fn run(path: &str) -> (i32, String) {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    let out = Command::new(env!("CARGO_BIN_EXE_ipart")).args(["run", &format!("{root}{path}")]).output().unwrap();
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn hello_syscalls() {
    let (code, out) = run("tests/fixtures/hello_arm64_ios");
    assert_eq!(code, 0);
    assert!(out.starts_with("hello, iOS!\n"));
}

#[test]
fn objc_greeter() {
    let (code, out) = run("tests/objc/greeter");
    assert_eq!(code, 42);
    assert!(out.contains("Bonjour depuis Objective-C"));
}
