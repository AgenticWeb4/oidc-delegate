# 04 · 从签名令牌读取身份

一次成功兑换会得到以下结构。值经过脱敏。

```json
{
  "access_token": "<header>.<payload>.<signature>",
  "token_type": "Bearer",
  "expires_in": 900,
  "id_token": "<header>.<payload>.<signature>"
}
```

| | Access Token（AT） | ID Token（IDT） |
| --- | --- | --- |
| 谁使用 | CLI 携带，CRM 验证 | 由发起登录的客户端验证 |
| 表达什么 | 资源访问凭证 | IdP 对用户认证结果的声明 |
| 本项目格式 | RS256 签名 JWT，typ 为 at+jwt | RS256 签名 JWT |
| 本项目有效期 | 900 秒，由 exp 限制 | 300 秒，由 exp 限制 |
| 本阶段操作 | CLI 校验关联，CRM 验证访问权限 | 验证后提取用户身份 |

第一阶段的 AT 是不透明随机值。第二阶段改用[签名 AT](08-jwt-access-token.md)，CLI 仍将其视为凭证，仅在进程内存中保存。响应里的 expires_in 对应 AT。不要把 ID Token 当成 API 的 Bearer 凭证。

## 一次验签能证明什么

1. CLI 预先配置了 Issuer。Discovery 取得 JWKS 地址，JWKS 给出 RSA 公钥的模数 n、指数 e 和标识 kid。私钥始终留在 IdP 进程。
2. [签发代码](../crates/idp/src/signing.rs)用私钥签名。JWT 的前两段是编码数据，任何拿到它的人都能解码。签名用于发现篡改，不提供保密性。
3. [验证代码](../crates/cli/src/verify.rs)将算法限制为 RS256，库从可信密钥集中选出对应公钥验证签名，并验证标准声明。只有完成这些检查才读取用户资料。

| 声明 | CLI 检查的问题 |
| --- | --- |
| iss | 是预期的本机签发方吗？ |
| aud | 这份声明适用于 oidc-cli 吗？ |
| exp | 是否已过期？ |
| iat | 签发时间是否早于过期时间，且最多比当前时间快 30 秒？ |
| nonce | 是否对应这一次登录？ |
| sub | 是否有非空的用户标识？ |
| at_hash | 收到的 AT 是否与签发时传入的 AT 相符？ |

本项目始终签发并要求 at_hash。这是实验的约定，授权码流程在令牌端点返回的 ID Token 可以省略它。校验摘要不能证明资源访问权限。

身份主键用 `(iss, sub)`。例如 Alice 在本服务中的标识为 `(http://127.0.0.1:8080, usr_001)`。name 和 email 用于显示，分别由 profile 和 email scope 控制。示例邮箱没有经过邮件验证。

## 为什么没有 UserInfo 和 Refresh Token

[UserInfo](https://openid.net/specs/openid-connect-core-1_0.html#UserInfo) 是由 AT 保护的资源。此处 IdP 已把所需资料放入签名 ID Token，CLI 可以直接完成验证。如果将来增加 UserInfo，应检查其 sub 与已验证的 ID Token 一致，再使用其他资料。

Refresh Token（RT）让客户端在授权仍有效时申请新的访问令牌。CLI 单次命令或交互会话结束后丢弃令牌，未请求 offline_access，也不签发、保存或兑换 RT。

重启 IdP 后再次读取 /jwks，可以看到新的 kid。使用新密钥集无法验证旧签名。已经取得旧公钥的验证方仍可能在令牌有效期内接受旧签名，换钥本身不能保证所有客户端立即撤销旧令牌。

参考 [OIDC Core §3.1.3.7](https://openid.net/specs/openid-connect-core-1_0.html#IDTokenValidation) 和 [Discovery](https://openid.net/specs/openid-connect-discovery-1_0.html)。
