# 12 · 从浏览器登录到 CRM 鉴权，20 题详解

建议先做 [第 11 章的自测](11-review.md)，再对照本章。想在终端重现结果，可以按 [CRM 实验](10-crm-experiments.md) 启动三个进程。所有示例都用本地虚构客户。

本章沿着 Alice 的一次操作展开。她登录后能列出 C001 和 C002，查 C003 时得到 404，修改 C001 又得到 403。**同一次登录，为什么结果不同？** 先看谁在做决定。

| 进程 | 输入 | 需要作出的判断 |
| --- | --- | --- |
| 身份提供商（IdP），兼任授权服务器 | 登录事务、密码、申请的权限 | 用户是谁，允许授予哪些权限 |
| 命令行客户端（CLI） | ID Token（IDT）和 Access Token（AT） | 身份声明是否可信，是否属于本次登录 |
| 客户管理系统（CRM），即资源服务器 | Bearer AT、请求的操作和客户数据 | 凭证能否用于本服务，是否允许对这条记录执行该操作 |

[登录与授权码](#login) · [令牌与公钥](#tokens) · [业务权限](#crm) · [生命周期与撤销](#lifetime)

<a id="login"></a>

## 一、从浏览器拿回授权码

### 01 · 从 crm shell 到客户列表，哪些请求经过浏览器？

**进入 shell 只完成登录。输入 list 后，CLI 才向 CRM 发出查询。** 在 [CLI 主程序](../crates/cli/src/main.rs) 中，先调用 session，再执行会话命令。

```mermaid
sequenceDiagram
    participant C as CLI
    participant B as 浏览器
    participant I as IdP
    participant R as CRM
    R->>I: 启动时读取 Discovery 和 JWKS
    C->>I: 登录前独立读取 Discovery 和 JWKS
    C->>B: 打开授权地址
    B->>I: GET /authorize
    I-->>B: 登录表单和事务 Cookie
    B->>I: POST /login，提交测试账号与授权确认
    I-->>B: 303，重定向到 CLI 端口
    B->>C: GET /callback，带 code 和 state
    C->>I: POST /token，带 code 和 verifier
    I-->>C: AT 和 IDT
    C->>C: 验证 IDT 与 at_hash
    Note over C: 等待输入 list
    C->>R: GET /api/customers，带 AT
    R-->>C: C001 和 C002
```

浏览器只参与授权、登录和回调。密码只交给 IdP。浏览器提示“已收到登录回调”时，CLI 可能尚未完成兑换和验签。

### 02 · 为什么先绑定临时端口？两个 CLI 怎么区分回调？

[session](../crates/cli/src/login.rs) 先绑定 `127.0.0.1:0`。系统分配可用端口后，CLI 才能生成真实的 redirect_uri，浏览器返回时也已有监听者。两个进程分别持有自己的端口、state、nonce 和 PKCE 秘密。端口负责把请求送到进程，state 再确认请求属于本次登录。

[授权端点](../crates/idp/src/authorize.rs) 只允许回环地址中端口变化，路径必须是 /callback。原生应用的回环回调可参考 [RFC 8252 §7.3](https://www.rfc-editor.org/rfc/rfc8252.html#section-7.3)。

### 03 · state、nonce 和 PKCE 分别在哪里生效？

| CLI 生成的值 | 谁检查 | 检查时点 | 不匹配的结果 |
| --- | --- | --- | --- |
| state | [CLI 回调服务](../crates/cli/src/callback.rs) | 兑换之前 | 回调返回 400，CLI 继续等正确请求 |
| PKCE verifier | [IdP 的 redeem_code](../crates/idp/src/token.rs) | 兑换时 | 由 verifier 重算 S256 挑战值，错误则返回 invalid_grant |
| nonce | [CLI 的 verify](../crates/cli/src/verify.rs) | 兑换之后 | 已收到令牌，但拒绝使用其中的身份 |

state 关联浏览器回调，PKCE 证明兑换方持有最初生成的秘密，nonce 把签名身份声明关联到本次登录。三者保护的环节不同。可以在 [HTTP 测试](../crates/cli/tests/login_flow.rs) 中找到先提交错误 state、再提交正确回调的例子。

### 04 · 密码正确但缺少事务 Cookie，会发码吗？

**不会。** [登录处理函数](../crates/idp/src/login.rs) 先用表单事务 ID 查找登录请求，并核对 Cookie。缺少或不匹配时返回 400，流程还没有进入验密。只有二者匹配，才会调用 [Argon2id 密码验证](../crates/idp/src/users.rs)。

服务器保留原请求的 scope、回调地址、nonce 和 challenge。即使有人改动表单，也不能用新的隐藏字段换掉原先申请的范围或回调目的地。

### 05 · 两个正确请求同时兑换，为什么只有一个能成功？

[临时存储的 take_if](../crates/idp/src/state.rs) 使用 Moka 对同一个键执行原子检查和删除。[令牌端点](../crates/idp/src/token.rs) 核对客户端、回调地址和 PKCE。匹配时执行 Remove，只有真正取出记录的请求才能继续签发。另一个请求找不到授权码，收到 400。

错误 verifier 对应 Nop，**本项目会保留未过期的授权码**，因此随后仍能用正确 verifier 兑换。授权码 60 秒过期。运行 `cargo test -p cli pkce_binding_and_concurrent_exchange` 可同时观察错误绑定、并发和重放。

<a id="tokens"></a>

## 二、签名可信，凭证就一定能用吗？

### 06 · 为什么从随机 AT 改为 JWT AT？

第一阶段的随机字符串没有可供 CRM 独立验证的声明，IdP 也没有保存它所对应的授权记录。若继续采用不透明令牌，就需要保存这种映射，让 CRM 通过受信任的查询服务或共享状态确认它是否有效、代表谁、有哪些权限。

第二阶段的 [AT 签发函数](../crates/idp/src/access_token.rs) 把 sub、aud、scope、exp 等声明一起签名。CRM 有可信公钥时可以离线验签。代价是签发后发生的权限变化不会自动写回已有 JWT，详见第 18 题。

### 07 · 两枚令牌用同一把私钥，为什么不能交换用途？

| 检查 | CLI 接受的 IDT | CRM 接受的 AT |
| --- | --- | --- |
| 面向谁 | aud 包含 oidc-cli | aud 包含 crm-api |
| 如何区分用途 | 按 OIDC 规则检查身份声明与本次 nonce | 明确要求 typ 为 at+jwt |
| 使用结果 | 显示用户身份 | 按 scope 和客户归属授权 |

[CRM](../crates/crm/src/authentication.rs) 在选钥前先拒绝错误的类型和算法，所以 IDT 可能还没走到验签就被拒绝。即使跳过类型检查，受众也不匹配。反方向上，AT 缺少 CLI 要求的身份关联信息，受众也不对。参见 [RFC 9068 §4](https://www.rfc-editor.org/rfc/rfc9068.html#section-4)。

### 08 · 只替换响应中的 AT，CLI 怎么发现？

[IdP 先签发 AT](../crates/idp/src/token.rs)，再把它传给 [IDT 签发库](../crates/idp/src/signing.rs)，由库生成受签名保护的 at_hash。[CLI](../crates/cli/src/verify.rs) 验证 IDT 后，重新计算收到的 AT 摘要并比较。替换 AT 会使两者不一致。

这只能确认两枚凭证的关联。Alice 是否能写仍由 CRM 判断。本实验要求 at_hash，其他授权码实现可以有不同策略。可运行 `cargo test -p cli valid_token_and_substituted_access_token`。

### 09 · 未知 kid 去哪里找？为什么不能让令牌自己指定地址？

[Keys::load](../crates/crm/src/jwks.rs) 从预配置的 issuer 出发，检查发现文档中的 issuer 和固定 JWKS 地址。收到请求后，kid 只用于在这套公钥中选钥。找不到时，CRM 尝试从既定地址刷新，两次请求触发的刷新至少相隔 5 秒。

未经验证的 Header 可以被构造。如果它同时决定公钥来源，伪造者就能自己提供一套与伪造签名匹配的公钥。当前 HTTP 实验还假设本机端口由预期进程占用。正式服务需要验证 HTTPS 服务器身份，详见 [OIDC Discovery §7](https://openid.net/specs/openid-connect-discovery-1_0.html#Security)。

### 10 · IdP 重启后，旧 AT、新 AT、旧 AT 为何得到不同结果？

假设用户有读权限，令牌尚未到期，原缓存仍有效，新密钥可以正常加载。IdP 重启产生新密钥，当前 JWKS 只发布新公钥。

| 顺序 | CRM 的公钥状态 | 查询结果 |
| --- | --- | --- |
| 旧 AT | 命中旧公钥，未触发刷新 | 200 |
| 新 AT | 未知 kid 触发刷新，新集合替换旧集合 | 200 |
| 再次使用旧 AT | 新集合没有旧公钥，刷新冷却期间也不能回退 | 401 |

换钥影响依赖这把密钥的所有令牌，不能精确表达“只撤销 Alice 的写权限”。运行 `cargo test -p cli crm_refreshes_unknown_key_after_rotation` 验证以上顺序。

<a id="crm"></a>

## 三、为什么能看列表，却改不了客户？

### 11 · 每条命令申请哪些业务权限？写是否包含读？

[Action::scopes](../crates/cli/src/crm.rs) 根据命令选择业务范围。各命令还会请求 openid、profile 和 email。

| 命令 | customers:read | customers:write |
| --- | :---: | :---: |
| login | — | — |
| crm list、crm get C001、crm shell | ✓ | — |
| crm update C001 --contact 张伟 | — | ✓ |
| crm shell --write | ✓ | ✓ |

**写权限不会自动包含读权限。** 成功 PATCH 的响应会带回这条更新后的客户数据，但用同一枚只写 AT 单独执行 GET 仍会得到 403。用 `cargo test -p cli crm_write_does_not_grant_read` 验证。

### 12 · Bob 申请写权限和 Alice 用只读 AT 写入，谁拒绝了谁？

Bob 的密码可以正确，但 [allowed_for](../crates/idp/src/scopes.rs) 不允许 usr_002 申请写权限。IdP 拒绝整次授权，回调带 access_denied，没有发码，也没有 PATCH 到达 CRM。

Alice 有资格申请写权限，但默认 shell 只申请读。她已经拿到签名有效的 AT。发起 PATCH 时，[Principal::require](../crates/crm/src/authentication.rs) 找不到 customers:write，CRM 返回 403。必须重新申请写权限，反复发送同一个请求不会提升权限。

### 13 · 为什么 C003 和 C999 都返回 404？

C003 属于 Bob，C999 不存在。[owned_customer_index](../crates/crm/src/customers.rs) 同时要求编号匹配且 owner_id 等于令牌中验证过的 sub。对 Alice 来说，两次查询都找不到可访问记录。若分别返回 403 和 404，调用方就能据此推断哪些编号存在。这是本项目的业务选择。

### 14 · 详情接口检查归属，列表接口还要检查吗？

**要。** 列表本身会返回客户编号、名称、联系人和负责人。去掉 [read 中的过滤](../crates/crm/src/customers.rs) 后，Alice 即使打不开 C003 的详情，也能从列表取得 Bob 的客户资料。

运行 `cargo test -p cli crm_owner_isolation_and_offline_verification`。测试比较两个人各自收到的完整编号集合，能发现多返回一条数据的错误。

### 15 · PATCH 多提交 owner_id 会怎样？

```json
{"contact":"张伟","owner_id":"usr_002"}
```

假设令牌有效，且 Content-Type 为 application/json。[Update](../crates/crm/src/customers.rs) 只有 contact，并标记了 serde 的 deny_unknown_fields。Axum 提取 JSON 时，Serde 拒绝额外字段，返回 **422**。此时尚未执行修改函数，两个字段都不会写入。单独提交空联系人会进入业务校验，返回 **400**。

### 16 · 如何从状态码和 WWW-Authenticate 定位问题？

| 请求 | HTTP | 本项目的响应线索 |
| --- | --- | --- |
| 没有 Authorization | 401 | Bearer realm="crm" |
| AT 格式错误、签名无效、过期、受众错误或拿 IDT 访问 | 401 | Bearer error="invalid_token" |
| 有效 AT，缺少写权限 | 403 | Bearer error="insufficient_scope", scope="customers:write" |
| 有操作权限，但编号不存在或不归自己 | 404 | not_found |
| 更新包含未知字段 | 422 | JSON 提取失败 |
| 权限、归属和参数都满足 | 200 | 返回业务数据 |

[错误响应](../crates/crm/src/error.rs) 可以帮助决定下一步。401 先排查令牌和验签公钥，403 检查需要的授权范围，404 检查编号与归属。参见 [RFC 6750 §3](https://www.rfc-editor.org/rfc/rfc6750.html#section-3)。

<a id="lifetime"></a>

## 四、当令牌还有效，权限却变了

先分清以下五个计时起点。第 17、18 题可以从当前代码推出结果。第 19、20 题讨论设计取舍，仓库没有实现刷新、撤销或在线令牌查询。

| 计时对象 | 时长 | 从何时开始 | 到期影响 |
| --- | --- | --- | --- |
| [登录事务](../crates/idp/src/state.rs) | 5 分钟 | IdP 创建这次登录事务 | 不能再提交该表单 |
| [授权码](../crates/idp/src/state.rs) | 60 秒 | 验密与授权通过，IdP 发码 | 不能再兑换 |
| [IDT](../crates/idp/src/signing.rs) | 5 分钟 | 签发 IDT | 不能再用它完成一次新的身份验证 |
| [AT](../crates/idp/src/access_token.rs) | 15 分钟 | 签发 AT | CRM 拒绝该凭证 |
| [JWKS 缓存](../crates/crm/src/jwks.rs) | 5 分钟 | CRM 成功加载公钥集 | 下次请求必须刷新，失败则拒绝 |

### 17 · 第 6 分钟 IDT 已过期，原 shell 还能读客户吗？

**可以。** 假设 Alice 申请了读权限，AT 有效，CRM 还能获得匹配的可信公钥。此时输入 list 不需要再次提交密码。

沿代码走三步就能看清原因。

1. [CLI 登录](../crates/cli/src/login.rs) 时，verify 校验 IDT 并提取 Identity。Session 保存验证结果和 AT，没有保存原始 IDT。
2. [Session::request](../crates/cli/src/crm.rs) 每次调用 CRM 时只发送 `Authorization: Bearer <AT>`。原 shell 不会重走登录流程。
3. [CRM 的 verify](../crates/crm/src/authentication.rs) 检查收到的 AT，自行读取其中的 exp。它既没有收到 IDT，也不按 IDT 的到期时间终止 CLI 会话。

假设两枚令牌都在 10:00 签发，客户归属不变。

| 时刻 | IDT | AT | 在原 shell 输入 list |
| --- | --- | --- | --- |
| 10:04 | 有效 | 有效 | 200 |
| 10:06 | 已过期 | 有效 | 公钥可用时 200 |
| 10:15 起 | 已过期 | 已过期 | 401，需退出并重新登录 |

**另一个 5 分钟可能改变结论。** 假设 CRM 在 09:58 加载了公钥，此后未刷新。10:03 缓存已经到期。10:06 请求到来时，如果 IdP 离线，CRM 无法取得可信密钥，会返回 401。此时 AT 本身还没过期，重新输入密码也修不好公钥服务。

可运行下面的实验。它先确认离线时缓存命中得到 200，再只推进 Tokio 的缓存时钟 301 秒，保持 JWT 使用的 UTC 时间不变，确认下一次请求得到 401。这样能单独验证缓存失效的影响。

```sh
cargo test -p cli crm_rejects_unexpired_token_when_offline_cache_expires
```

### 18 · 第 3 分钟收回写权限，第 4 分钟旧 AT 还能写吗？

**只改变 IdP 的授权规则，旧 AT 通常还能写。如果 CRM 已把客户转给 Bob，Alice 的下一次修改就会失败。** 假设没有换钥，AT 和公钥缓存仍有效，提交的联系人合法。

```text
10:00  Alice 取得读写 AT，sub=usr_001，exp=10:15
10:03  管理员改变一处状态
10:04  Alice 用原 AT 请求 PATCH /api/customers/C001
```

| 10:03 改了哪里 | CRM 在 10:04 能看到什么 | 结果 |
| --- | --- | --- |
| IdP 不再允许 Alice 申请写权限 | 原 AT 仍有 customers:write，C001 仍归 Alice | 200 |
| CRM 把 C001 的负责人改为 Bob | AT 仍有写权限，但记录的 owner_id 已是 usr_002 | 404 |
| 请求本来就只带只读 AT | 在检查归属之前就缺少写权限 | 403 |

[IdP](../crates/idp/src/login.rs) 在发放授权码前调用 allowed_for，签入 AT 的 scope 记录了当时的决定。[CRM](../crates/crm/src/customers.rs) 每次修改都先检查 scope，然后在写锁保护下读取当前负责人。**一个判断引用签发时的数据，另一个引用请求时的数据。**

项目没有管理员权限变更接口，以上前两行是代码推演。修改 IdP 源码再重启会同时换钥，不能据此断言撤销已经生效。普通 PATCH 也不能修改 owner_id。

如果要求旧 AT 尽快失效，需要让 CRM 获得更新的信息。例如按 jti 检查撤销记录，按用户检查权限版本，或向授权服务器查询当前状态。jti 只是标识，项目还没有撤销表。缩短 AT 有效期只能限制最长等待时间。参见 [RFC 7009 §2.1](https://www.rfc-editor.org/rfc/rfc7009.html#section-2.1)。

### 19 · Refresh Token 交给谁？换取新 AT 时要检查什么？

**Refresh Token（RT）只交给授权服务器的令牌端点。CRM 只需要 AT。** [当前 /token](../crates/idp/src/token.rs) 仅处理 authorization_code，成功响应没有 RT。下图是为了理解两种凭证的接收方，不能在当前程序中执行。

```mermaid
sequenceDiagram
    participant C as CLI
    participant I as 授权服务器
    participant R as CRM
    C->>I: 首次授权码兑换
    I-->>C: IDT、AT1 和可选的 RT1
    C->>R: 使用 AT1 请求客户
    R-->>C: 返回客户数据
    Note over C,I: 假设授权仍有效且采用 RT 轮换
    C->>I: POST /token，提交 RT1
    I->>I: 校验客户端和授权，重新决定范围
    I-->>C: 新 AT2 和 RT2，RT1 失效
    C->>R: 使用 AT2 请求客户
```

**为什么分开？** AT 每次请求都会到达资源服务器，泄露后可能在剩余有效期内被使用。RT 通常使用得更少、有效期更长，泄露后可能让持有者持续换取新 AT。把 RT 发给 CRM 会让业务服务额外接触续期凭证。规范没有要求所有客户端都获发 RT，也没有固定天数。参见 [RFC 6749 §1.5](https://www.rfc-editor.org/rfc/rfc6749.html#section-1.5)。

**如何避免续期恢复已收回的权限？** 如果未来给这个公共 CLI 增加续期，授权服务器应确认 RT 有效、未被撤销、属于本客户端和原授权，并检查用户与客户端的当前状态。新授权范围不得超出原始授权。项目可以在此基础上重新计算允许的范围。

| 判断依据 | Alice 的示例 |
| --- | --- |
| 最初同意的范围 | 读、写 |
| 客户端当前允许的范围 | 读、写 |
| 用户当前还能获得的范围 | 读 |
| 刷新时请求的范围 | 读、写 |
| 可授予的上限 | 读，也可按策略拒绝并要求重新授权 |

反方向同样重要。若最初只同意读，后来 Alice 获得写资格，旧 RT 也不能自动升级到写。参见 [RFC 6749 §6](https://www.rfc-editor.org/rfc/rfc6749.html#section-6)。

**是否每次都要换 RT？** 对公共客户端，[RFC 9700 §4.14.2](https://www.rfc-editor.org/rfc/rfc9700.html#section-4.14.2) 要求用发送者约束或刷新令牌轮换来检测重放。若采用轮换，RT1 换成 RT2 后，服务器保留关联关系。再次收到失效的 RT1 时，应按重用策略撤销关联的活跃刷新凭证，并要求重新授权。客户端还应避免并发刷新和盲目重试。

**撤销续期能力与撤销当前访问权是两个问题。** 即便 RT 已失效，已经发出的 AT 仍可能通过 CRM 的离线验签。也不能看到任意 401 就反复刷新，第 17 题的公钥故障就是反例。

### 20 · 30 秒内停权，同时允许断网读 10 分钟，能否保证？

**在题设下不能同时严格保证。** 假定 CRM 与授权系统完全失联，且没有独立通道可以传递停权消息。考虑同一枚尚未过期的 AT。

| 时刻 | 情况 A | 情况 B |
| --- | --- | --- |
| 10:00:00 | Alice 正常登录 | Alice 正常登录 |
| 10:01:00 | CRM 与 IdP 失联 | CRM 与 IdP 失联 |
| 10:01:10 | 无人调整权限 | 管理员停用 Alice |
| 10:02:00 | 业务要求允许读取 | 距停权已 50 秒，业务要求拒绝 |

10:02 时，两边 CRM 收到的 AT、缓存公钥、客户数据和最后一次同步的用户状态完全相同。它无法区分这两种情况。放行会违反 B 的停权期限，拒绝会违反 A 的离线可用性。签名算法再强也无法传递断网后发生的事件。

**当前实现连离线 10 分钟都不能承诺。** 从故障发生时起，离线可用窗口至多受 AT 剩余寿命和公钥缓存剩余寿命中较短者限制。例如 AT 还剩 12 分钟，公钥缓存只剩 40 秒，40 秒后下一个请求就需要刷新公钥。延长公钥缓存也不会让 CRM 得知 Alice 已经停权。

**与业务方先确认哪条要求不能放宽。**

| 业务选择 | 可考虑的机制 | 必须接受的代价 |
| --- | --- | --- |
| 所有读取都必须在 30 秒内停权 | 在线检查授权状态，超过允许的状态年龄就拒绝。把请求耗时、传播和时钟误差计入 30 秒预算 | 失联超过预算后，正常用户也可能无法读取 |
| 普通读取优先保证离线可用 | 仅对批准的低风险数据允许有界离线访问，敏感读取和写入要求新鲜授权 | 明确接受普通数据的停权延迟，且仍须满足凭证和验签条件 |
| IdP 单点故障时仍要满足两项要求 | 部署独立、冗余的状态服务或可靠撤销事件通道，监测最新同步时间并支持补偿 | 改变了“没有其他通道”的前提。所有通道失效时仍要选择拒绝或降级 |

令牌内省（Introspection）能让 CRM 向授权服务器查询 active 状态。若缓存了查询结果，撤销传播仍会有延迟。**公钥缓存回答“这枚令牌能否验签”，内省缓存回答“上次查询时它是否仍有效”。** 两者不能替代。参见 [RFC 7662 §4](https://www.rfc-editor.org/rfc/rfc7662.html#section-4)。

## 回到终端验证

以下命令从仓库根目录运行。它们只验证已实现的行为，不需要手动启动服务。

```sh
cargo test --workspace --locked
cargo test -p cli --test login_flow crm_ -- --nocapture
cargo test -p cli pkce_binding_and_concurrent_exchange
cargo test -p cli valid_token_and_substituted_access_token
```

最后复盘一次 Alice 修改客户的请求。先说明 IdP 何时授予 write，再指出 CRM 在哪里读到它，最后找出客户负责人在哪一步参与判断。能区分这三件事，就能解释为什么一枚签名正确、尚未过期的令牌有时仍然会被拒绝。

[返回自测](11-review.md) · [运行 CRM 实验](10-crm-experiments.md) · [项目首页](../README.md)
