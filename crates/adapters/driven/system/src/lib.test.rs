//! The environment as the account database and the process give it.

use super::home_in;

const PASSWD: &str = "root:x:0:0:root:/root:/bin/bash\nbob:x:1000:1000:Bob:/home/bob:/bin/zsh\n\
                      nohome:x:2:2:::/bin/false\n";

#[test]
fn test_a_users_home_is_the_sixth_field_of_their_line() {
    assert_eq!(home_in(PASSWD, "bob"), Some("/home/bob".to_string()));
    assert_eq!(home_in(PASSWD, "root"), Some("/root".to_string()));
}

#[test]
fn test_no_such_user_or_no_home_is_none() {
    assert_eq!(home_in(PASSWD, "alice"), None);
    assert_eq!(home_in(PASSWD, "nohome"), None);
    assert_eq!(home_in(PASSWD, "bo"), None);
}
