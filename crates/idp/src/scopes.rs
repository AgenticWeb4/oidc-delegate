// 唯一注册客户端的权限表，供发现文档、登录页和授权检查共同使用。
pub const SCOPES: &[(&str, &str)] = &[
    ("openid", "确认你的登录身份"),
    ("profile", "读取姓名"),
    ("email", "读取邮箱"),
    ("customers:read", "查看你负责的客户"),
    ("customers:write", "修改你负责的客户的联系人"),
];

fn describe(name: &str) -> Option<&'static str> {
    SCOPES
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, label)| *label)
}

pub fn valid_for_login(scope: &str) -> bool {
    scope.split(' ').any(|name| name == "openid")
        && scope.split(' ').all(|name| describe(name).is_some())
}

pub fn allowed_for(subject: &str, scope: &str) -> bool {
    scope.split(' ').all(|s| match s {
        "customers:write" => subject == "usr_001",
        "customers:read" => matches!(subject, "usr_001" | "usr_002"),
        _ => describe(s).is_some(),
    })
}

pub fn permissions(scope: &str) -> Vec<&'static str> {
    scope.split(' ').filter_map(describe).collect()
}
