# 06 · 源码阅读与断点

先打开 [cli/src/login.rs](../crates/cli/src/login.rs)。沿着六个 step 读一遍，把浏览器打开到回调返回的部分当成一个函数调用。第二遍再切换到 IdP。

| 顺序 | 断点位置 | 建议观察 |
| --- | --- | --- |
| 1 | [discovery.rs](../crates/idp/src/discovery.rs) 的 configuration、jwks | CLI 如何知道该往哪里发请求，为什么只需公钥 |
| 2 | [CLI login.rs](../crates/cli/src/login.rs) 的 open_browser | 授权 URL 的 scope、回调端口、challenge。verifier 留在当前进程 |
| 3 | [authorize.rs](../crates/idp/src/authorize.rs) 的 is_registered_redirect | 为什么只允许回环地址且仅端口可变 |
| 4 | [IdP login.rs](../crates/idp/src/login.rs) 的 login | 表单中的事务 ID 与浏览器 Cookie 如何关联 |
| 5 | [users.rs](../crates/idp/src/users.rs) 的 authenticate | Argon2id 如何验证公开测试用户的密码 |
| 6 | [callback.rs](../crates/cli/src/callback.rs) 的 wait | 检查 state 后如何通过一次性通道交给登录任务 |
| 7 | [token.rs](../crates/idp/src/token.rs) 的 redeem_code | IdP 如何从 verifier 重算 challenge |
| 8 | [state.rs](../crates/idp/src/state.rs) 的 take_if | 授权码何时被删除 |
| 9 | [signing.rs](../crates/idp/src/signing.rs) 的 issue | sub、aud、nonce 与用户资料怎样进入 ID Token |
| 10 | [verify.rs](../crates/cli/src/verify.rs) 的 verify | 对比 claims 验证前后，观察何时可以使用身份 |

## 调试方式

执行 `cargo build --workspace` 后，分别调试 `target/debug/idp` 和 `target/debug/cli`，给后者传入参数 `login --verbose`。先启动服务端，等待它打印地址。断点会消耗时间，CLI 的 HTTP 请求超时为 10 秒，授权码有效期为 60 秒。

如果只想调试一处判断，直接在编辑器中运行对应测试。例如选择 wrong_nonce，在 token.claims 那一行暂停，不会受浏览器回调时限影响。

## 代码边界

Axum 负责路由、表单与临时回调服务，Tokio 负责异步任务。openidconnect 及其复用的 oauth2 类型负责协议对象、PKCE、签名和验证。Askama 在编译时生成登录模板，默认转义用户名。三个可执行程序通过 HTTP 通信，CLI 仅在测试依赖中引入 IdP 和 CRM。第二阶段从 [CRM 命令](../crates/cli/src/crm.rs) 继续阅读。

服务端采用最小授权码流程，未覆盖完整 OIDC Provider 的所有参数和错误分支，也未做协议认证。公开测试凭据、HTTP 和进程内存储只适用于本地学习。
