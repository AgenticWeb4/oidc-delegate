# 10 · CRM 实验与自测

先按 [README](../README.md) 启动 IdP、CRM 和只读 shell。观察两边的 --verbose 输出。

## 实验一 · 同一个人，同一枚 AT

用 alice / alice123 登录，在 shell 依次运行下列命令。

```text
list
get C001
get C003
update C001 --contact 张伟
exit
```

列表只有 C001、C002。查询 C001 成功，C003 返回 404。修改 C001 返回 403。对比 CRM 的日志，判断请求在哪一步停止。

## 实验二 · 换权限，再换用户

运行 `cargo run -p cli -- crm shell --write --verbose`，用 Alice 登录。执行下列命令。

```text
update C001 --contact 张伟
get C001
update C003 --contact 张伟
exit
```

第一次修改和回读应显示张伟。最后一次返回 404。再用 bob / bob123 登录同一条读写命令，观察 access_denied。去掉 --write 后，Bob 可以列出 C003 和 C004。重启 CRM 可重置数据。

## 实验三 · 关停 IdP

刚启动 CRM 并完成登录后，只停止自己启动的 IdP。在原 shell 执行 list，缓存有效时仍应得到 200。另开终端重新登录则无法取得配置。缓存到期后 CRM 无法刷新公钥，旧请求也会失败。重新启动 IdP 后，新登录使用新的 kid，CRM 成功刷新后不再接受旧密钥。若刚尝试过刷新，等 5 秒再试。

## 自动复现

```sh
cargo test --workspace --locked
cargo test -p cli --test login_flow crm_ -- --nocapture
cargo test -p cli bob_cannot_obtain_write_permission
cargo test -p cli pkce_binding_and_concurrent_exchange
cargo test -p crm
```

[HTTP 测试](../crates/cli/tests/login_flow.rs)使用真实签发的令牌，覆盖换钥、断开 IdP、拒绝 ID Token、权限不足和归属检查。[验签测试](../crates/crm/src/authentication/tests.rs)独立构造有效签名的错误声明，区分签名错误和声明错误。

## 先预测，再运行

1. 两种令牌使用相同私钥，为什么 CRM 拒绝 ID Token？
2. Alice 拥有写权限，为何第一次修改 C001 仍失败？
3. 把只读 AT 换成读写 AT，能否修改 C003？哪一行代码决定结果？
4. Bob 申请写权限失败时，CRM 有没有收到 PATCH？
5. IdP 已停止，已有会话和新登录为什么表现不同？
6. AT 有效期为 15 分钟，能否保证其间每一次请求都能成功？举两个原因。
