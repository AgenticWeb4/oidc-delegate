# 03 · 为什么只拿到授权码还不够

CLI 每次登录都调用一次 `PkceCodeChallenge::new_random_sha256()`，获得一对值。

| 值 | 保存位置 | 何时发送 |
| --- | --- | --- |
| code_verifier | CLI 内存 | 兑换授权码时发给令牌端点 |
| code_challenge | CLI 生成，IdP 记录 | 浏览器打开授权页面时 |

S256 的关系为 `BASE64URL(SHA256(ASCII(verifier)))`，编码去掉填充。两端都复用库实现。IdP 只接受 S256，并检查 verifier 是 43 到 128 个允许的 ASCII 字符。

[授权端点](../crates/idp/src/authorize.rs)检查 challenge 后，IdP 把它连同客户端、回调地址、scope、nonce 存入登录事务。通过验密后，IdP 把事务中的授权信息和用户关联到新生成的随机 code。该 code 只在 60 秒内有效。

[令牌端点](../crates/idp/src/token.rs)根据收到的 verifier 重算 challenge，用常量时间比较检查一致性。[Store::take_if](../crates/idp/src/state.rs) 在同一把锁内检查有效期与绑定关系，成功后删除记录，再释放锁。密码验证和签名操作都在锁外进行。

## 实验

```sh
cargo test -p cli pkce_binding_and_concurrent_exchange -- --nocapture
```

打开[对应测试](../crates/cli/tests/login_flow.rs)，在 redeem 调用前暂停。先观察缺少 verifier、提供错误 verifier、修改 client_id 和修改回调地址四种失败。接着两个任务同时携带正确参数兑换，只有一个返回 200，另一个得到 400。再用相同 code 重试仍然失败。

三个检查各自解决不同的问题。state 将回调关联到发起登录的 CLI 请求，PKCE 将授权码绑定到持有 verifier 的进程，nonce 将签名身份声明关联到本次登录。

参考 [RFC 7636 §4](https://www.rfc-editor.org/rfc/rfc7636.html#section-4) 和 [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700.html)。
