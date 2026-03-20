use std::io::Write;
use std::process::{Command, Stdio};

fn run_script(commands: &[&str]) -> Vec<String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-db"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("failed to spawn process");

    let stdin = child.stdin.as_mut().unwrap();
    for cmd in commands{
        writeln!(stdin, "{}", cmd).unwrap();
    }

    let output = child.wait_with_output().unwrap();
    String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .map(|l| l.replace("philipp-db> ",""))
        .map(|l| l.to_string())
        .collect()
}

#[test]
fn insert_and_retrieve_a_row() {
    let results = run_script(&["insert 1 user1 person1@mail.com", "select", ".exit"]);
    assert!(results.contains(&"(1,user1,person1@mail.com)".to_string()));
}

#[test]
fn prints_error_when_table_is_full(){
    let commands : Vec<String> = (1..=1401)
        .map(|i| format!("insert {i} user{i} person{i}@mail.com"))
        .chain(std::iter::once(".exit".to_string()))
        .collect();
    
    let refs: Vec<&str> = commands.iter().map(|s| s.as_str()).collect();
    let results = run_script(&refs);
    assert!(results.contains(&"Insert failed. Table is full.".to_string()));
}

#[test]
fn username_too_long() {
    let results = run_script(&["insert 1 usernameiswaytoolongusernameiswaytoolongusernameiswaytoolongusernameiswaytoolong email"]);
    assert!(results.contains(&"Some String is too long: insert 1 usernameiswaytoolongusernameiswaytoolongusernameiswaytoolongusernameiswaytoolong email".to_string()));
}

#[test]
fn negative_id() {
    let results = run_script(&["insert -1 user email"]);
    assert!(results.contains(&"This ID is not allowed: insert -1 user email".to_string()));
}