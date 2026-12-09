# 更新日志

本项目所有重要变更都会记录在此文件中。

格式基于 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/)，
并遵循 [语义化版本](https://semver.org/lang/zh-CN/spec/v2.0.0.html)。

身份数据在 `identities/` 的 KDBX 中，靠 Syncthing，不写入此日志。

## [Unreleased]

- 新增账号可直接选择当前身份的已有邮箱、手机号作为登录方式，用户名可后补；AI 与管理界面共用录入表单，创建及关联一次保存，不复制来源密码。列表和 AI 查询在用户名为空时展示关联来源。
- `make organize` 跟随当前设置语言补齐已有身份的个人信息预设，统一复用新建与初始化逻辑；预览确认后备份并保存，保留自定义内容，语言迁移冲突时中止。
- 账号支持通过 UUID 关联多个登录邮箱、手机号；整理可提取明确登录资料、复用或新建来源，歧义由用户选择，不合并账号或复制密码。
- 管理界面新增登录方式操作、来源反向查询和条目跳转；编辑被引用来源需确认，删除前须解除关联。AI 只读查询返回登录关系，关联操作在本地选择并确认。
- 修复 KDBX 4 时间戳未正确识别导致快速连续编辑被合并校验拒绝的问题，新建或整理后可立即修改资料。
- 新身份使用第一层 `ID` 根群组，预建资料、联系方式、账号、邮箱和事件群组；个人资料按身份档案、教育、工作、地址、车辆和健康维度分条目保存。
- `make organize` 可将旧项目根群组提升到第一层 `ID`，联系方式归入 `ID_contacts`，并保留原有条目数据。
- 设置新增中文 / English 语言选择，切换本地 TUI、提示、菜单、AI 回复和新建身份预设；管理界面增加联系方式筛选和录入入口。
- 新增 `make init`，可按当前或指定语言初始化已有 KDBX 的 ID 群组、个人信息预设和内置字段名称。
- 修复目录诊断将项目自带的 `identities/README.md` 误报为异常。

## [0.2.1] — 2026-11-19

- Track `identities/README.md` as a safe guide while continuing to exclude all KDBX files; document using the project root `ID/` as the Syncthing folder.
- Added the project tagline: “Helping you manage your many identities, elegantly.”
- Clarified the project identity as a multi-identity manager in the README and repository description.
- Added an MIT license, a concise English README, an English documentation set, and a categorized Chinese documentation set under `docs/`.
- 统一 KDBX 项目结构为第一层 `ID` 及其 `ID_info`、`ID_account`、`ID_emails`、`ID_events` 子群组；`make organize` 可迁移旧路径和 `Passwords/ID`，保留 UUID、密码、受保护字段、附件与历史，冲突时中止且不删除空群组。
- 新建身份直接创建第一层 `ID` 及 `ID/ID_info/身份档案`；查询、邮箱归类、事件保存和 TUI 路径统一使用新标记。KeePassXC-Browser 的新凭据保存组由用户手动设为 `ID/ID_account`，项目不修改插件配置。
- AI 只读查询支持账号、邮箱、基础信息和关键词筛选；账号结果带完整条目路径、分组、公开字段、受保护字段名称和附件数量，便于关联云主账号与子账号，但不发送密码、密钥或附件内容。
- 云主账号与子账号在 AI 流程中使用独立条目；密钥操作绑定完整子账号标题，文件导入由本地附件选择器完成。管理界面增加独立邮箱筛选，`type=email` 只显示 `ID/ID_emails`。
- 可在设置开启 Syncthing 同步交接：打开身份前确认同步，修改后退出等待指定设备收到完整同版本 KDBX；离线、超时、错误及冲突不会报告交接成功，API key 保存在本机机密配置。
- AI 区分账号密码与恢复码等受保护属性，恢复资料写入所属账号，目标不明时选择已有条目；`pass-set field=...` 支持本地多行隐藏录入、覆盖确认和加密备份。
- 写入账号时不再静默覆盖同名账号的登录名：`make item`、AI 草稿写入遇到已有账号会拒绝并提示改用 `make manage` 编辑，避免新增账号取代原账号。
- Make 自动识别 PATH 与 rustup 用户目录中的 Cargo，缺少工具链时提示安装方法；补充 Debian 环境安装说明。
- 邮箱使用原生 `ID/ID_emails` 群组，TUI 可新增邮箱、手动归类和选择常用属性；恢复资料使用受保护字段。整理已有邮箱时保留 UUID、密码、附件、历史和原始属性，补充已知字段别名，冲突不覆盖。
- TUI 展开条目后按 `c` 选择并复制或临时查看自定义字段；查看支持多行滚动、返回隐藏与明文权限实时撤销。`make pass field=字段名` 支持同样的字段取用，重新验证主密码，保护值不进入列表、日志或 AI 对话。
- 新增 `make remove`，本地确认并重新验证后，将指定身份完整归档并撤销其临时凭证；取消、验证失败或写入占用时不移动原文件。
- Make 帮助按用途分组；密码新增与修改统一为 `pass-set`，`generate=1` 生成强密码，明文查看并入 `pass show=1`。移除重复的 `list`、`pass-list`、`show`、`pass-add`、`pass-add-manual`、`pass-edit`、`pass-show` 入口，同步精简 Rust CLI。
- 管理界面、AI 助手和设置在解锁、再次验证及录入密码时保持全屏，使用居中密码框与固定圆点；支持清空、取消和缩放，不再跳回普通终端提示。
- TUI 附件导入支持目录浏览、翻页、隐藏文件和路径补全；可粘贴带空格或引号的路径，SSH 下明确区分服务器文件。选好文件后才再次验证，保留原文件，取消选择不写库。
- 身份文件简化为 `identities/<身份>.kdbx`，新建身份不再复制旧模板目录；兼容旧路径，新旧库同时存在时拒绝选择，Syncthing 冲突副本不列为身份，锁文件归入本机配置缓存。
- `make organize` 可将旧根目录或旧项目群组中的基础信息统一为原生 `ID/ID_info/身份档案`，保留群组与条目 UUID、字段保护、密码、附件及历史；保存前本地确认并备份，冲突时保留原库。
- 新建身份时直接设置并确认独立主密码，自动创建原生 `ID/ID_info/身份档案` 基础信息条目；取消或密码不一致不创建身份，初始化验证后才发布加密库，不再使用配置中的共享初始密码。
- 新建内容使用 KDBX 原生 `ID/ID_info`、`ID/ID_account`、`ID/ID_events` 群组，邮箱使用 `ID/ID_emails`；TUI 按实际路径分组，原生 UUID 与 CustomData 保持群组改名后的识别。新增 `make organize`，确认后整理带项目标记的旧根条目，保留 UUID、密码、附件和历史，其他原有条目及群组不移动。
- 项目转为 Rust 命令行与全屏 TUI；保留 Make 入口，移除 SQLite 运行依赖、数据库命令和旧 Web 服务。
- 所有身份资料归入各自 KDBX：账号与密码使用同一原生条目，个人资料集中为“基础信息”的原生自定义字段，事件使用事件条目。
- TUI 读取原生图标编号，支持图标修改、普通与受保护字段、维度备注、附件导入导出，以及加密备份后删除。
- KeePassXC 负责加解密与合并；XML 只在 Linux 匿名内存中处理，保存校验字段、保护标记、图标和附件内容，检查外部更新后原子替换。
- 移除 SQLite 读取及迁移入口；测试不再依赖 SQLite，旧数据库文件不自动删除。Syncthing 不再同步旧数据库和明文导出目录。
- AI 查询仅获取普通资料和原生密码字段是否为空，密码与受保护值留在本地。普通设置仍在 TOML，密钥保留在本机秘密配置。
- 主密码空闲五分钟主动清除，高权限操作重新验证；保留 SSH 剪贴板自测、全局明文开关与临时凭证。

## [0.1.1] — 2026-10-29

相对 v0.1.0 的 dev 进度快照（tag 指向含 Web AI 的提交；`main` 合入见 PR #3）。

### Added

- **配置**：根目录 `config` 改为 `.env`（权限 600，Syncthing 同步）；入库模板 `.env.example`（`kdbx_initial_password`、`WEB_PASSWORD`、AI 相关键）
- **安全**：`make check` 自检（ignore、git 追踪、权限、追踪文件明文扫描）
- **终端**：Makefile 与主要脚本彩色输出，非 TTY 自动无色
- **AI 整理**：`make ai id=<身份>`（必选身份或交互询问）；展示「AI 说明」与「模型原始 JSON」；空 `identity` 禁止写 SQLite
- **AI 用密码**：`make grant` / `make use` / `make grants` / `make revoke`；`grant-secret.sh`、`secret-exec.sh`、`revoke-grant.sh`；kdbx 条目 Tags 分级（`ai-auto` / 无标签 / `ai-deny`）
- **kdbx 标签**：`scripts/tag-entry.sh`、`make tag`（CLI 写 Tags，补 keepassxc-cli 只读限制）
- **Web**：`/ai` 对话助手（会话存库、草稿勾选确认写 SQLite、机密只提醒、可展开模型原始 JSON）；Compose 从 `.env` 注入 `AI_*`；`web/package-lock.json`、`next-env.d.ts` 供 Docker `npm ci` 与本地构建
- **文档**：GUIDE 场景四（分级授权）、Web AI 说明；MAINTENANCE 临时凭证与 tag 维护；README「keepassxc-cli 局限」

### Changed

- `scripts/add-identity.sh`、`scripts/ai-organize.py`、security-check 等改为读取 `.env`
- SQLite schema 增加 `ai_sessions` / `ai_messages`（Web AI 历史）

## [0.1.0] — 2026-10-29

首个阶段性 tag（`main` 稳定线基准）。

### Added

- 身份管理：`scripts/add-identity.sh`、`make new`；kdbx 初始密码来自根目录 `config`
- 密码：`make pass` / `pass-add` / `pass-list` 等，机密只进 `.kdbx`
- 非机密信息：共用 SQLite `data/id.db`，`make item` / `event` / `show`
- Web：Next.js + Docker（`make web`），编辑 SQLite 非机密条目
- 部署：`main` / `dev` 分支；`.gitignore` / `.stignore` 与 Syncthing 错开
- 文档：`README`、`docs/zh-CN/GUIDE.md`、`docs/zh-CN/MAINTENANCE.md`

[Unreleased]: https://github.com/GeneWang1226/ID/compare/v0.1.1...dev
[0.2.1]: https://github.com/GeneWang1226/ID/compare/v0.2.0...v0.2.1
[0.1.1]: https://github.com/GeneWang1226/ID/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/GeneWang1226/ID/releases/tag/v0.1.0
