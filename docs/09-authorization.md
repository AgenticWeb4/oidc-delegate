# 09 · 认证通过以后，谁能改哪条记录

## 第一道判断在 IdP

[授权请求](../crates/idp/src/authorize.rs)先检查客户端及允许申请的范围。登录页显示服务端保存的权限清单。提交后，[登录处理函数](../crates/idp/src/login.rs)验密，再检查[账号允许的权限](../crates/idp/src/scopes.rs)。任一申请项超出权限就拒绝整次授权，不发授权码。

| 用户 | 可获权限 | 负责客户 |
| --- | --- | --- |
| Alice / usr_001 | customers:read、customers:write | C001 星河科技、C002 远山制造 |
| Bob / usr_002 | customers:read | C003 云帆物流、C004 青禾商业 |

Bob 申请写权限会在这里收到 access_denied。Alice 有资格申请写入，但只读登录得到的令牌仍然只能读。

## 第二道判断在 CRM

| 请求 | 必要范围 | 数据限制 |
| --- | --- | --- |
| GET /api/customers | customers:read | 仅返回本人负责的客户 |
| GET /api/customers/{id} | customers:read | 编号与负责人同时匹配 |
| PATCH /api/customers/{id} | customers:write | 编号与负责人同时匹配，仅修改 contact |

PATCH 示例为 `{"contact":"张伟"}`。联系人去除首尾空白后需为 1 到 64 个字符，拒绝控制字符。附带 owner_id 等未知字段会被拒绝。写权限不自动包含读权限。

## 看响应定位问题

| 状态 | 示例 | 下一步 |
| --- | --- | --- |
| 401 | 缺少 AT、提交 ID Token、过期、签名失败 | 检查 WWW-Authenticate、签发方和公钥 |
| 403 | Alice 用只读 AT 修改 C001 | 查看响应头要求的 scope，重新申请权限 |
| 404 | Alice 查询 C003 或不存在的编号 | 检查编号和归属，服务端不区分这两种情况 |
| 400 / 422 | 空联系人 / 额外 owner_id 字段 | 修正请求体 |

[错误映射](../crates/crm/src/error.rs)遵循 [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750.html) 的 Bearer 质询方式。隐藏客户存在性的 404 属于本项目的业务选择。
