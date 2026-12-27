# OIDC Delegate

用三个 Rust 程序跟踪一次登录和一次客户查询。浏览器把密码提交给本地身份提供商（IdP），命令行客户端（CLI）用授权码换取令牌，通过公钥验签后显示用户身份。

第一阶段通过授权码和 PKCE S256 登录。第二阶段让 CRM 独立验证 Access Token，按权限和客户归属决定是否放行。无需数据库、Docker、云账号或前端构建工具。

## 跑一次登录

安装 [Rust 稳定版](https://rustup.rs/) 和系统默认浏览器。首次编译需要联网下载依赖。

```sh
git clone https://github.com/AgenticWeb4/oidc-delegate.git
cd oidc-delegate
cargo build --workspace --locked
cargo run -p idp
```

等到终端出现 `http://127.0.0.1:8080`，在同一目录的第二个终端执行

```sh
cargo run -p cli -- login --verbose
```

在浏览器中选择一个测试账号输入。**请只用下表中的公开测试密码。**

| 用户名 | 密码 | 预期 Subject |
| --- | --- | --- |
| alice | alice123 | usr_001 |
| bob | bob123 | usr_002 |

看到「已收到登录回调」后，回到终端确认结果。以 Alice 为例，最后几行如下。

```text
登录成功

  用户       Alice
  邮箱       alice@example.test
  Subject    usr_001
  Issuer     http://127.0.0.1:8080
  Client     oidc-cli

  Access Token    Bearer · 900 秒
  ID Token        RS256  · 300 秒
```

去掉 `--verbose` 查看简洁输出。无法自动打开浏览器时加 `--no-browser`，将完整授权地址复制到同一台电脑的浏览器。不要分享授权地址、回调 URL 或凭证。CLI 验证完成后自动退出，完成全部实验后用 Ctrl+C 关闭 IdP。

## 第二阶段 · 访问 CRM

保持 IdP 运行。在另一个终端启动 CRM，等它打印公钥已缓存，再用第三个终端启动 CLI。

```sh
# 终端二
cargo run -p crm -- --verbose
```

```sh
# 终端三
cargo run -p cli -- crm shell --verbose
```

使用 Alice 登录，依次在 `crm>` 提示符中输入以下命令。观察 200、404、403 的区别。

```text
list
get C003
update C001 --contact 张伟
exit
```

要修改客户，重新运行 `cargo run -p cli -- crm shell --write --verbose` 并用 Alice 确认读写授权。Bob 只有读权限。重启 CRM 会恢复示例数据。

如果 8080 上已有旧版 IdP，在**三个终端分别**执行 `export OIDC_PORT=18080`，再从启动新版 IdP 开始。CRM 仍监听 127.0.0.1:8081。

[07 资源服务器与时序图](docs/07-resource-server.md) · [08 JWT 验签与换钥](docs/08-jwt-access-token.md) · [09 权限检查](docs/09-authorization.md) · [10 实验与自测](docs/10-crm-experiments.md)

### 第二阶段复习

先做 [11 · 两阶段代码对照与 20 道源码自测](docs/11-review.md)，再看 [12 · 20 题详解](docs/12-answers.md)。[最后四题](docs/12-answers.md#lifetime) 重点讨论令牌到期、权限收回和离线访问。刷新与撤销只作设计讨论。

## 登录时观察什么

```mermaid
sequenceDiagram
    participant C as CLI
    participant B as 浏览器
    participant I as 本机 IdP
    C->>I: 发现端点，取得 JWKS 公钥
    C->>B: 打开授权地址，携带 PKCE challenge
    B->>I: 用户提交本地账号和密码
    I-->>B: 303 重定向，携带 code 和 state
    B->>C: 访问临时回调端口
    C->>I: 提交 code 和 verifier
    I-->>C: Access Token 和签名 ID Token
    C->>C: 验证身份后显示用户信息
```

| 你想弄清的问题 | 阅读与实验 |
| --- | --- |
| 如何启动、检查服务、排查失败？ | [01 快速开始](docs/01-getting-started.md) |
| 为何浏览器只把授权码带回 CLI？ | [02 登录时序与 HTTP 报文](docs/02-login-flow.md) |
| 拿到授权码还需要什么？ | [03 PKCE 与一次性授权码](docs/03-pkce.md) |
| 谁验证令牌，怎样识别用户？ | [04 AT、ID Token 与 JWKS](docs/04-tokens.md) |
| 换掉 AT、改动身份声明会怎样？ | [05 可复现的验证实验](docs/05-experiments.md) |
| 从哪个函数开始打断点？ | [06 源码阅读](docs/06-code-reading.md) |

## 测试

```sh
cargo test --workspace --locked
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```

[集成测试](crates/cli/tests/login_flow.rs)自行启动临时 HTTP 服务，通过表单和 Cookie 模拟浏览器。无需先启动 IdP。签名和密码校验都使用真实库。

## 使用边界

这是本地教学实现。IdP 只监听 IPv4 回环地址，使用 HTTP、公开测试账号和内存状态，重启会生成新密钥。请勿对外开放、转发端口或用于真实用户。正式 OIDC 服务要求 HTTPS，本机 CLI 回调的 HTTP 例外不适用于 IdP。

这里只注册了一个受信任的本地学习客户端，登录即同意向它提供请求的资料。没有长期会话、Refresh Token、UserInfo 或身份委托。CRM 仅操作内存中的虚构客户。

[Apache-2.0](LICENSE)
