use argon2::{Argon2, PasswordHash, PasswordVerifier};

#[derive(Clone, Copy)]
pub struct User {
    pub sub: &'static str,
    pub name: &'static str,
    pub email: &'static str,
}

pub fn authenticate(username: &str, password: &str) -> Option<User> {
    let alice = User {
        sub: "usr_001",
        name: "Alice",
        email: "alice@example.test",
    };
    let bob = User {
        sub: "usr_002",
        name: "Bob",
        email: "bob@example.test",
    };
    const ALICE_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$INZWbH8B+oXMK+XCumregA$nm8ZU/XSTbNlIMkpMxOfT4+PwVwoPb7YyT93cLU/1Hw";
    const BOB_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$s2Jh8ZcUxKjK4T6uXwu1MQ$kSkjG5w4yUGn1jO6hE7+MMKss1PsLuWQj7KMO4VOGZc";
    let (user, hash) = match username {
        "alice" => (Some(alice), ALICE_HASH),
        "bob" => (Some(bob), BOB_HASH),
        _ => (None, ALICE_HASH),
    };
    // 未知用户也执行一次验密，统一返回失败信息。
    Argon2::default()
        .verify_password(password.as_bytes(), &PasswordHash::new(hash).ok()?)
        .ok()?;
    user
}
