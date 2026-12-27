# 05 · 可复现的验证实验

从仓库根目录运行。每个测试都自行准备密钥和数据，无需真实账号。用例中“通过”表示观察到了预期结果，包括正确地拒绝请求。

## 浏览器手动验收

1. 启动 IdP，再运行 `cargo run -p cli -- login --verbose`。输入 alice 和错误密码。页面应保留用户名、清空密码，CLI 仍在等待。
2. 重试 alice123。浏览器提示返回终端，CLI 显示 usr_001。重新登录 Bob 应得到 usr_002。
3. 再次登录并点击取消。CLI 应以非零状态退出，显示 access_denied，不进行令牌兑换。
4. 停止 IdP 再运行 CLI。程序应在发现阶段报错。重启后可继续实验。

## HTTP 集成测试

```sh
cargo test -p cli --test login_flow -- --nocapture
```

[测试代码](../crates/cli/tests/login_flow.rs)使用临时端口，禁止自动跟随重定向，逐个检查 HTTP 响应。

| 测试名 | 观察点 |
| --- | --- |
| alice_and_bob_login | 两个用户交替登录，同一用户 sub 稳定。先注入错误 state，回调端点拒绝并继续等待。 |
| cancel_login | 取消后 CLI 收到 access_denied。 |
| wrong_password_and_unknown_user | 未知用户与错误密码得到相同提示，缺少 Cookie 的表单返回 400。 |
| public_keys_only | 检查 issuer、公钥字段、私钥参数缺失和 UserInfo 未发布。 |
| invalid_authorization_requests | 拒绝未注册客户端和地址，校验 openid、nonce、S256 与响应类型。 |
| pkce_binding_and_concurrent_exchange | 检查 verifier、客户端及回调绑定，并发兑换仅一次成功，响应没有 RT。 |

## 分开验证签名与声明

```sh
cargo test -p cli verify::tests
cargo test -p idp expired_record_cannot_be_used
```

在[验签测试](../crates/cli/src/verify/tests.rs)中比较三种情况。

- `changed_subject_breaks_signature` 把已签名的 usr_001 改为 usr_002，保留原签名。验证失败。
- `wrong_audience` 先修改受众再用正确密钥签名。签名有效，客户端仍会拒绝。wrong_issuer、wrong_nonce、expired_token 和 future_issued_at 也采用这种方式隔离单个检查。
- `valid_token_and_substituted_access_token` 先用原 AT 验证成功，再换成另一份 AT，检查 at_hash 能否发现不一致。

还可以查看错误签名密钥、未允许的算法和缺少 ID Token。内存存储的过期测试把有效期设为零，验证登录事务和授权码共用的过期判断，无需等待真实超时。
