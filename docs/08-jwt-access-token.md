# 08 · 一把公钥，两类令牌

[IdP](../crates/idp/src/signing.rs) 每次启动生成一对 RSA 密钥。[AT 签发函数](../crates/idp/src/access_token.rs) 和 ID Token 签发函数共用这把私钥。先生成 AT，再把它交给 ID Token 签发函数计算 at_hash。

| 检查 | CLI 验证 ID Token | CRM 验证 Access Token |
| --- | --- | --- |
| 目标受众 aud | oidc-cli | crm-api |
| 登录关联 | nonce、at_hash | 不依赖浏览器会话 |
| 身份 | sub、姓名和邮箱 | sub |
| 权限 | 不从 ID Token 读取业务权限 | scope 按空格拆分，逐项匹配 |
| 时间 | 300 秒 | 900 秒 |

本地 AT 头部为 RS256、at+jwt 和随机 kid。以下展示只读登录的内容，时间仅作示例。

```json
{
  "iss": "http://127.0.0.1:8080",
  "aud": "crm-api",
  "sub": "usr_001",
  "client_id": "oidc-cli",
  "scope": "customers:read",
  "iat": 1767225600,
  "exp": 1767226500,
  "jti": "<随机令牌标识>"
}
```

jti 标识某次签发，同一个 AT 可多次请求。普通 login 的 AT 没有业务范围，项目用空字符串表示。CLI 不靠解析 AT 判定能否访问数据，CRM 每次独立决定。

## 公钥从哪里来

1. [Keys::load](../crates/crm/src/jwks.rs) 以本机配置的 issuer 为起点，检查发现文档的 issuer 和固定 JWKS 地址，禁用代理和自动重定向。
2. [authenticate](../crates/crm/src/authentication.rs) 先拒绝错误算法或类型。未验签的 kid 仅用于在已配置的密钥集中选钥。ID Token 即使用相同私钥签名也无法通过 AT 类型和受众要求。
3. jsonwebtoken 验证 RS256 签名、iss、aud、exp 和可选 nbf。CRM 还要求存在 sub、client_id、scope、iat 和 jti，拒绝签发时间超前超过 30 秒的令牌。随后才构造 Principal。
4. JWKS 缓存 300 秒。过期或遇到未知 kid 时尝试刷新，两次刷新至少间隔 5 秒。若当前请求没有可用可信密钥，就返回 401。缓存有效且 kid 命中时不用访问 IdP。

公钥只能验证由对应私钥签发的内容。这里假设本地端口由预期进程占用，HTTP 无法证明服务器身份。正式部署需要可信的 HTTPS 配置。本实验没有即时撤销，刷新前旧密钥仍可能有效。

参考 [RFC 9068](https://www.rfc-editor.org/rfc/rfc9068.html) 和 [OIDC Discovery §7](https://openid.net/specs/openid-connect-discovery-1_0.html#Security)。
