# 11 · 从登录到资源授权，20 道源码自测

先预测，再打开对应文件找证据。完成后查看 [20 题详解](12-answers.md)。每道题尽量说出判断发生在哪个进程、依据哪个字段、失败时看到什么。第 17 至 20 题为下一阶段的设计练习，当前代码没有实现续期和撤销。

## 先把两个阶段对齐

| 阅读入口 | 第一阶段（583acfe） | 当前版本 | 为什么改 |
| --- | --- | --- | --- |
| [登录入口](../crates/cli/src/main.rs) | 只运行 login | 保留 login，新增 crm 命令 | 登录成功后还要调用 API |
| [授权范围](../crates/idp/src/scopes.rs) | openid、profile、email | 增加 customers:read 和 customers:write | 用户身份和允许的操作要分开表达 |
| [令牌端点](../crates/idp/src/token.rs) | 随机 AT 与签名 IDT | 两种令牌分别签名 | CRM 要能独立验证 AT |
| [CLI 会话](../crates/cli/src/login.rs) | 验证 IDT，返回身份 | 会话在内存中保留 AT | 多个请求可以复用授权，不必反复输入密码 |
| [CRM](../crates/crm/src/authentication.rs) | 没有资源服务器 | 验证 AT、检查范围及客户归属 | 即使绕过 CLI 直接调用 API，权限仍由 CRM 执行 |

**避免混用版本。** 重新编译不会替换运行中的进程。旧 IdP 不识别客户权限，也不会签发可供 CRM 验签的 JWT AT。先核对三个终端的 OIDC_PORT，再检查 Discovery 的 scopes_supported。如果默认端口已有旧服务，可在三个终端分别执行 `export OIDC_PORT=18080` 后启动新版本。对照第一阶段源码可运行 `git show 583acfe:crates/idp/src/token.rs`，无需切换当前工作区。

## 1–5 · 浏览器和授权码

阅读 [CLI 登录](../crates/cli/src/login.rs)、[回调](../crates/cli/src/callback.rs)、[IdP 登录](../crates/idp/src/login.rs) 和 [临时存储](../crates/idp/src/state.rs)。

1. 从输入 `crm shell` 到出现客户列表，哪些请求经过浏览器？哪一步才真的发出客户查询？
2. 为什么 CLI 在打开浏览器前就绑定临时端口？两个 CLI 同时登录时，各自如何认领回调？
3. 回调中的 state 错了和 ID Token 中的 nonce 错了，分别在哪一步停止？哪种情况已经兑换了令牌？
4. 浏览器提交了正确密码，但没有事务 Cookie，会签发授权码吗？为什么授权范围保存在服务端？
5. 两个请求同时携带正确 code 和 verifier 到达 /token，哪段代码保证只有一个成功？错误 verifier 会消费 code 吗？

## 6–10 · 令牌与信任

阅读 [AT 签发](../crates/idp/src/access_token.rs)、[IDT 验证](../crates/cli/src/verify.rs)、[公钥缓存](../crates/crm/src/jwks.rs) 和 [CRM 验证](../crates/crm/src/authentication.rs)。

6. 第一阶段的随机 AT 和第二阶段的 JWT AT 分别能让独立的 CRM 知道什么？如果继续使用随机 AT，还需要谁参与验证？
7. 两枚令牌用同一把私钥签名，交换用途时分别会被哪些检查拒绝？请对照 typ 和 aud。
8. 替换令牌响应里的 AT，保留原 IDT，CLI 会在哪里发现？这个检查能证明 Alice 有写权限吗？
9. 收到未知 kid 时，CRM 去哪里找新公钥？为什么不能让令牌自己决定从哪个 URL 下载公钥？
10. IdP 重启后，按“旧 AT、新 AT、旧 AT”的顺序访问 CRM。假设原缓存仍有效、允许刷新，为什么三次结果不同？

## 11–16 · CRM 的权限边界

阅读 [CLI 操作](../crates/cli/src/crm.rs)、[权限表](../crates/idp/src/scopes.rs)、[客户访问](../crates/crm/src/customers.rs) 和 [HTTP 测试](../crates/cli/tests/login_flow.rs)。

11. 比较 login、crm list、crm update、crm shell --write，分别请求哪些业务范围？单次写操作会自动获得读权限吗？
12. Bob 申请读写和 Alice 持只读令牌修改客户，哪次失败发生在 IdP？哪次发生在 CRM？比较错误信息。
13. Alice 持读写令牌查询 C003 和 C999，为什么收到相同的状态码？如果返回不同结果，会泄露什么？
14. 如果从列表查询中删掉负责人过滤，但保留详情接口检查，会泄露哪些数据？哪个测试能发现？
15. 为什么 PATCH 只允许 contact？请求同时包含 owner_id 时，哪个库在哪一步拒绝它？数据是否被修改？
16. 不带 Authorization、带格式错误的 AT、带有效但缺少写权限的 AT，分别得到什么状态码？如何从 WWW-Authenticate 继续定位？

## 17–20 · 凭证生命周期与设计取舍

17. 登录后第 6 分钟，IDT 已过期，AT 还有效。如果 CRM 能刷新公钥，原 shell 能否继续读取？这时是否必须重新验密？
18. 第 3 分钟管理员在 IdP 收回 Alice 的写权限。第 4 分钟旧 AT 仍能否写入？如果直接在 CRM 更换客户负责人，结果有何不同？
19. 假如将来引入 Refresh Token，CLI 要向哪个端点提交它？为什么不能把它交给 CRM？再次签发 AT 时应重新检查哪些权限？
20. 企业要求停权后 30 秒内生效，同时希望 IdP 离线 10 分钟仍能读客户。若断网期间没有其他状态同步通道，能否同时保证两点？你会怎样向业务方说明取舍？

## 怎样判断自己准备好了

挑第 3、5、10、12、18 题，各画出一条请求路径，标注决定结果的函数和数据。再用第 20 题解释离线验签和及时撤销之间的取舍。想验证预测时可运行 [实验与自动化测试](10-crm-experiments.md)。
