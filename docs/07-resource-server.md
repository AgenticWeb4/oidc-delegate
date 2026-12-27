# 07 · 从登录到查询客户

Alice 在 CLI 输入 list 时，CRM 怎么知道应该给她哪两条数据？运行 [README 的三个终端](../README.md)，同时观察 CLI 和 CRM 的详细输出。

```mermaid
sequenceDiagram
    actor A as Alice
    participant C as CLI
    participant B as 浏览器
    participant I as IdP 与授权服务器
    participant R as CRM 资源服务器
    R->>I: 启动时请求 Discovery 和 JWKS
    I-->>R: 公钥集
    A->>C: crm shell
    C->>I: 独立请求 Discovery 和 JWKS
    C->>B: 打开携带 PKCE 和 customers:read 的授权地址
    B->>I: 登录并确认权限
    I->>I: 验证密码和 Alice 可申请的范围
    I-->>B: 303 回调
    B->>C: code 与 state
    C->>I: code 与 verifier
    I-->>C: ID Token 和 Access Token
    C->>C: 验证身份和 at_hash
    A->>C: list
    C->>R: GET /api/customers 携带 AT
    R->>R: 验签、检查范围、筛选负责人
    R-->>C: C001 和 C002
```

## 跟踪一次 GET

[CLI](../crates/cli/src/crm.rs) 把 AT 放进 Authorization 请求头。下方为脱敏示例。

```http
GET /api/customers HTTP/1.1
Host: 127.0.0.1:8081
Authorization: Bearer <AT>
```

[CRM 路由](../crates/crm/src/lib.rs)把列表和详情请求交给 read。执行函数体前，Axum 先调用 [Principal 提取器](../crates/crm/src/authentication.rs)。认证失败直接结束请求。成功后，[客户模块](../crates/crm/src/customers.rs)检查读取权限，再按 owner_id 筛选。当前只信任一个固定 issuer，因此用它签发的 sub 关联客户。

CLI 不传用户名和负责人参数。任何拿到有效 Bearer 凭证的人都可能在有效期内使用它，不要把它复制到聊天、日志或在线 JWT 解析工具。

## 命令如何申请权限

| 在项目根目录执行 | 申请的业务权限 |
| --- | --- |
| `cargo run -p cli -- login` | 无 |
| `cargo run -p cli -- crm list` | 读 |
| `cargo run -p cli -- crm get C001` | 读 |
| `cargo run -p cli -- crm update C001 --contact 张伟` | 写 |
| `cargo run -p cli -- crm shell` | 读 |
| `cargo run -p cli -- crm shell --write` | 读和写 |

每个进程登录一次。Shell 支持 list、get、update 和 exit，使用空白分隔参数，联系人示例请用不含空格的名字。可加 --verbose 或 --no-browser。AT 过期后退出 shell 重新登录。
