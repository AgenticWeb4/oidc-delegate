# 01 · 快速开始

在仓库根目录运行以下命令。项目使用 Rust 2024 edition 和 Cargo Workspace，建议使用当前稳定版工具链。

```sh
rustc --version
cargo build --workspace --locked
cargo run -p idp
```

IdP 启动时生成 RSA 密钥，监听 127.0.0.1 的 8080 端口。另开终端查看公开配置。

```sh
curl -s http://127.0.0.1:8080/.well-known/openid-configuration
curl -s http://127.0.0.1:8080/jwks
cargo run -p cli -- login
```

先用 `alice / alice123` 登录。再运行下方命令，用 `bob / bob123` 登录。对比两次的 Issuer、Subject 和回调端口。签发方保持相同，用户标识发生变化，端口由系统动态分配。

```sh
cargo run -p cli -- login --verbose
```

编译完成后也可以直接运行 `target/debug/idp` 与 `target/debug/cli login --verbose`。Windows 下对应程序名带 .exe。运行时无需外网。

## 常见问题

| 现象 | 如何处理 |
| --- | --- |
| 无法获取配置或公钥 | 确认 IdP 已启动，检查上面的两个 curl 请求。使用 127.0.0.1，服务端校验 Host。 |
| 8080 已占用 | 检查是否已启动过 IdP。不要随意停止其他服务。 |
| 浏览器没有打开 | 运行 `cargo run -p cli -- login --no-browser`，使用本次打印的完整 URL。 |
| 页面提示登录请求失效 | 请允许本机 Cookie，保持在同一浏览器，重新从 CLI 开始。 |
| 收到回调但终端登录失败 | 检查终端错误。授权码只有 60 秒，调试断点或中途重启 IdP 都可能导致兑换失败。 |
| 旧回调页面刷新后连接失败 | CLI 仅在等待登录时监听临时端口。重新运行登录命令即可。 |

关闭浏览器标签不会主动通知 CLI。点击「取消」可结束等待，也可以在终端按 Ctrl+C。CLI 最长等待 5 分钟。

下一步阅读 [登录时序](02-login-flow.md)。
