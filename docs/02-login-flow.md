# 02 · 跟踪一次授权码登录

OAuth 2.0 定义客户端如何取得访问凭证。OpenID Connect（OIDC）在此基础上增加身份声明和验证规则。请求中的 `openid` 表明客户端需要 OIDC 身份认证。

```mermaid
sequenceDiagram
    autonumber
    actor U as 用户
    participant C as CLI
    participant B as 浏览器
    participant I as IdP
    U->>C: login
    C->>I: GET /.well-known/openid-configuration
    I-->>C: issuer 和端点地址
    C->>I: GET /jwks
    I-->>C: 带 kid 的公钥
    C->>C: 监听随机端口，生成 state、nonce 和 PKCE
    C->>B: 打开授权 URL
    B->>I: GET /authorize
    I-->>B: 登录表单和事务 Cookie
    U->>B: 填写账号密码
    B->>I: POST /login
    I->>I: 验证事务和 Argon2id 密码哈希
    alt 密码错误
        I-->>B: 新表单与通用错误提示
    else 登录成功
        I-->>B: 303 Location 指向回调地址
        B->>C: GET /callback?code=...&state=...
        C->>C: 校验 state
        C-->>B: 请返回终端
        C->>I: POST /token
        I->>I: 检查绑定信息、PKCE 和有效期，消费授权码
        I-->>C: 返回 AT 和 ID Token
        C->>C: 验签、验证声明与 at_hash
        C-->>U: 显示已验证的身份
    end
```

## 看看两条通道

浏览器访问的授权请求如下。为了便于阅读，示例展开了 URL 编码并省略随机值。

```text
GET /authorize
  response_type=code
  client_id=oidc-cli
  redirect_uri=http://127.0.0.1:51982/callback
  scope=openid profile email
  state=<请求标识>
  nonce=<本次身份请求的随机值>
  code_challenge=<挑战值>
  code_challenge_method=S256
```

IdP 校验 client_id 和回调地址，仅允许指定的回环主机、路径与动态端口。授权参数存在服务端。登录表单携带随机事务标识，浏览器同时送回匹配的 HttpOnly Cookie。IdP 用 Argon2id 验证密码。用户取消时，浏览器带回 `error=access_denied` 和原始 state。

成功后 CLI 将回调的 state 和自己生成的值比较。错误 state 不触发兑换，CLI 继续等待。正确回调中的 code 才进入第二条通道，CLI 直接发送表单给 IdP。

```http
POST /token HTTP/1.1
Host: 127.0.0.1:8080
Content-Type: application/x-www-form-urlencoded

grant_type=authorization_code&client_id=oidc-cli&code=...&redirect_uri=...&code_verifier=...
```

浏览器没有参与这个 POST。CLI 属于公共客户端，程序可分发给任何人，不能靠内置共享密码证明身份。下一章观察 [PKCE 的作用](03-pkce.md)。

参考 [OIDC Core §3.1](https://openid.net/specs/openid-connect-core-1_0.html#CodeFlowAuth) 和 [RFC 8252 §7.3](https://www.rfc-editor.org/rfc/rfc8252.html#section-7.3)。
