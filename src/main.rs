use anyhow::Result;
use clap::{Args, Parser, Subcommand};
use id_manager::{
    Project, ai, browser, clipboard, config, doctor, grants, identity, import, maintenance,
    store::{self, Store},
    syncthing, ui,
    vault::Session,
};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "id", version, about = "本地身份管理：账号、密码与个人信息")]
struct Cli {
    #[arg(long, env = "ID_ROOT", default_value = ".", global = true)]
    root: PathBuf,
    #[command(subcommand)]
    command: Commands,
}
#[derive(Args)]
struct Identity {
    #[arg(long = "id", alias = "identity", env = "ID_ENTRY_ID")]
    id: Option<String>,
}
#[derive(Args)]
struct Entry {
    #[command(flatten)]
    identity: Identity,
    #[arg(long, env = "ID_ENTRY_TITLE")]
    title: Option<String>,
    #[arg(long = "user", alias = "username", env = "ID_ENTRY_USER")]
    user: Option<String>,
}
#[derive(Subcommand)]
enum Commands {
    /// 将项目群组统一整理到第一层 ID
    Organize {
        #[command(flatten)]
        identity: Identity,
    },
    /// 初始化已有 KDBX 的 ID 群组、个人信息预设和语言
    Init {
        #[command(flatten)]
        identity: Identity,
        #[arg(
            long = "language",
            alias = "lang",
            env = "ID_LANGUAGE",
            default_value = "current",
            value_parser = ["current", "select", "zh-CN", "en"]
        )]
        language: String,
    },
    /// 新建独立身份密码库
    New {
        #[command(flatten)]
        identity: Identity,
    },
    /// 移除身份，将原文件归档到本机 backups/removed-identities
    Remove {
        #[command(flatten)]
        identity: Identity,
    },
    /// 管理账号、密码和个人信息
    Manage {
        #[command(flatten)]
        identity: Identity,
        #[arg(long="type",env="ID_LIST_TYPE",default_value="all",value_parser=["all","account","contact","email","password","info"])]
        view: String,
        #[arg(long = "cat", env = "ID_LIST_CATEGORY", default_value = "")]
        category: String,
    },
    /// 复制密码或指定字段；--show 明文查看，须设置允许并重新验证
    Pass {
        #[command(flatten)]
        entry: Entry,
        #[arg(long, env = "ID_ENTRY_FIELD", default_value = "Password")]
        field: String,
        #[arg(long, env = "ID_PASS_SHOW", value_parser = clap::builder::BoolishValueParser::new())]
        show: bool,
    },
    /// 新增或修改密码，或录入已有条目的受保护字段
    PassSet {
        #[command(flatten)]
        entry: Entry,
        #[arg(long, env = "ID_ENTRY_FIELD", default_value = "Password")]
        field: String,
        #[arg(long, env = "ID_PASS_GENERATE", value_parser = clap::builder::BoolishValueParser::new())]
        generate: bool,
    },
    /// 修改密码库主密码
    Passwd {
        #[command(flatten)]
        identity: Identity,
    },
    /// 交互修改设置和 API key
    Settings,
    /// 自测终端剪贴板
    ClipboardCheck,
    /// AI 整理非机密资料，密码操作留在本地
    Ai {
        #[command(flatten)]
        identity: Identity,
        #[arg(long, env = "ID_INPUT_FILE")]
        file: Option<PathBuf>,
    },
    /// 写入或修改非机密资料
    Item {
        #[command(flatten)]
        identity: Identity,
        #[arg(long, env = "ID_ITEM_CATEGORY")]
        cat: Option<String>,
        #[arg(long, env = "ID_ITEM_KEY")]
        key: Option<String>,
        #[arg(long, env = "ID_ITEM_VALUE")]
        value: Option<String>,
        #[arg(long, env = "ID_ITEM_NOTE")]
        note: Option<String>,
    },
    /// 记录事件
    Event {
        #[command(flatten)]
        identity: Identity,
        #[arg(long, env = "ID_EVENT_TITLE")]
        title: Option<String>,
        #[arg(long, env = "ID_EVENT_DETAIL")]
        detail: Option<String>,
    },
    /// 备份所有身份的加密密码库
    Backup,
    /// 各身份密码库状态
    Status,
    /// 检查身份目录；--fix 经确认后归档冲突库和遗留加密备份
    Doctor {
        #[command(flatten)]
        identity: Identity,
        #[arg(long, env = "ID_DOCTOR_FIX", value_parser = clap::builder::BoolishValueParser::new())]
        fix: bool,
    },
    /// 安全检查
    Check,
    /// 导入账号表，保存到各身份 KDBX
    Import {
        file: PathBuf,
        #[arg(long = "owner")]
        owners: Vec<String>,
    },
    /// 签发临时凭证
    Grant {
        #[command(flatten)]
        entry: Entry,
        #[arg(long, env = "ID_GRANT_TTL")]
        ttl: Option<u64>,
    },
    /// 使用临时凭证代执行，秘密通过 ID_SECRET 注入子进程
    Use {
        #[arg(long, env = "ID_GRANT_TOKEN")]
        token: Option<String>,
        #[arg(long, env = "ID_GRANT_COMMAND")]
        cmd: Option<String>,
    },
    /// 查看活跃临时凭证
    Grants,
    /// 撤销临时凭证
    Revoke {
        #[arg(long, env = "ID_GRANT_TOKEN")]
        token: Option<String>,
        #[arg(long)]
        all: bool,
    },
    /// 修改密码条目 Tags（需要再次验证）
    Tag {
        #[command(flatten)]
        entry: Entry,
        #[arg(long, env = "ID_ENTRY_TAGS")]
        tags: Option<String>,
    },
}
fn ask(value: Option<String>, prompt: &str) -> Result<String> {
    match value.filter(|s| !s.is_empty()) {
        Some(v) => Ok(v),
        None => ui::input(prompt),
    }
}
fn optional(value: Option<String>, prompt: &str) -> Result<String> {
    match value {
        Some(v) => Ok(v),
        None => ui::input(prompt),
    }
}
fn role(
    project: &Project,
    args: Identity,
    handoff: &mut Option<syncthing::Handoff>,
) -> Result<String> {
    let id = identity::select(project, args.id.as_deref())?;
    *handoff = syncthing::Handoff::begin(project, &id)?;
    Ok(id)
}

fn requested_language(project: &Project, requested: &str) -> Result<String> {
    match requested {
        "current" => Ok(config::Config::load(project)?.ui.language),
        "zh-CN" | "en" => Ok(requested.into()),
        "select" => {
            let choices = vec!["中文（简体）".into(), "English".into()];
            Ok(
                if ui::choose(ui::text("选择 KDBX 语言", "Select KDBX language"), &choices)?
                    == Some(1)
                {
                    "en"
                } else {
                    "zh-CN"
                }
                .into(),
            )
        }
        _ => anyhow::bail!("语言必须是 current、select、zh-CN 或 en"),
    }
}

fn execute(cli: Cli, handoff: &mut Option<syncthing::Handoff>) -> Result<()> {
    let project = Project::open(&cli.root)?;
    ui::set_english(config::Config::load(&project)?.ui.language == "en");
    let session = Session::default();
    match cli.command {
        Commands::New { identity } => {
            let prompt = if config::Config::load(&project)?.ui.language == "en" {
                "Identity name: "
            } else {
                "新身份名: "
            };
            let name = ask(identity.id, prompt)?;
            maintenance::new_identity(&project, &name)?;
        }
        Commands::Init { identity, language } => {
            let id = role(&project, identity, handoff)?;
            let language = requested_language(&project, &language)?;
            Store::open(&project, &id, &session)?.initialize(&language)?;
        }
        Commands::Remove { identity } => {
            let terminal = ui::Terminal::new(true)?;
            let id = identity::select(&project, identity.id.as_deref())?;
            let archive = maintenance::remove_identity(&project, &id, &session)?;
            drop(terminal);
            if let Some(path) = archive {
                println!(
                    "已移除身份 {id}，原文件保留在 {}。",
                    path.strip_prefix(&project.root)?.display()
                );
            } else {
                println!("已取消移除。");
            }
        }
        Commands::Manage {
            identity,
            view,
            category,
        } => {
            let _terminal = ui::Terminal::new(true)?;
            let id = role(&project, identity, handoff)?;
            browser::manage(&project, &id, view, category, &session, None)?;
        }
        Commands::Pass { entry, field, show } => {
            let id = role(&project, entry.identity, handoff)?;
            clipboard::pass(
                &project,
                &id,
                entry.title.as_deref(),
                &field,
                show,
                &session,
            )?;
        }
        Commands::PassSet {
            entry,
            field,
            generate,
        } => {
            let id = role(&project, entry.identity, handoff)?;
            if field == "Password" {
                import::fill(
                    &project,
                    &id,
                    entry.title.as_deref(),
                    entry.user.as_deref(),
                    generate,
                    &session,
                )?;
            } else {
                anyhow::ensure!(
                    !generate && entry.user.is_none(),
                    "字段录入不支持 generate 或 user"
                );
                store::write_secret_field(&project, &id, entry.title.as_deref(), &field, &session)?;
            }
        }
        Commands::Passwd { identity } => {
            let id = role(&project, identity, handoff)?;
            let vault = identity::vault(&project, &id)?;
            session.unlock(&vault, true)?;
            let first = ui::secret(ui::text("新主密码: ", "New master password: "))?;
            let second = ui::secret(ui::text(
                "再次输入新主密码: ",
                "Confirm new master password: ",
            ))?;
            anyhow::ensure!(
                first.bytes() == second.bytes() && !first.is_empty(),
                "两次输入不一致，或主密码为空"
            );
            let _lock = store::write_lock(&project, &id)?;
            store::backup(&project, &id)?;
            session.run(
                &vault,
                "db-edit",
                &["--set-password".into()],
                &[&first, &second],
            )?;
            session.lock();
            println!("主密码已修改。");
        }
        Commands::Settings => config::settings(&project)?,
        Commands::ClipboardCheck => {
            clipboard::check(&project, true)?;
        }
        Commands::Ai { identity, file } => {
            let _terminal = ui::Terminal::new(true)?;
            let id = role(&project, identity, handoff)?;
            ai::chat(&project, &id, file.as_deref(), &session)?;
        }
        Commands::Item {
            identity,
            cat,
            key,
            value,
            note,
        } => {
            let id = role(&project, identity, handoff)?;
            let cat = ask(cat, "分类: ")?;
            let key = ask(key, "名称: ")?;
            let value = ask(value, "内容: ")?;
            let note = optional(note, "备注（可空）: ")?;
            Store::open(&project, &id, &session)?.put(&id, &cat, &key, &value, &note)?;
            println!("已保存。");
        }
        Commands::Event {
            identity,
            title,
            detail,
        } => {
            let id = role(&project, identity, handoff)?;
            Store::open(&project, &id, &session)?.event(
                &id,
                &ask(title, "事件标题: ")?,
                &optional(detail, "详情（可空）: ")?,
            )?;
            println!("已记录。");
        }
        Commands::Organize { identity } => {
            let id = role(&project, identity, handoff)?;
            Store::open(&project, &id, &session)?.organize()?;
        }
        Commands::Backup => {
            for id in identity::names(&project)? {
                let path = store::backup(&project, &id)?;
                println!("{}  {}", id, path.strip_prefix(&project.root)?.display());
            }
        }
        Commands::Status => {
            for id in identity::names(&project)? {
                println!(
                    "{}  KDBX {}",
                    id,
                    if identity::vault(&project, &id).is_ok() {
                        "就绪"
                    } else {
                        "未创建"
                    }
                );
            }
            let report = doctor::scan(&project, None)?;
            if !report.is_clean() {
                println!(
                    "目录异常：{} 项，运行 make doctor 查看。",
                    report.issue_count()
                );
            }
        }
        Commands::Doctor { identity, fix } => doctor::run(
            &project,
            identity.id.as_deref().filter(|s| !s.is_empty()),
            fix,
        )?,
        Commands::Check => id_manager::security::check(&project)?,
        Commands::Import { file, owners } => import::accounts(&project, &file, &owners, &session)?,
        Commands::Grant { entry, ttl } => {
            let id = role(&project, entry.identity, handoff)?;
            let title = ask(entry.title, "条目标题: ")?;
            grants::grant(&project, &id, &title, ttl, &session)?;
        }
        Commands::Use { token, cmd } => {
            let token = ask(token, "凭证 token: ")?;
            let cmd = ask(cmd, "执行命令: ")?;
            let code = grants::use_grant(&project, &token, &cmd)?;
            if code != 0 {
                anyhow::bail!("命令退出码 {code}");
            }
        }
        Commands::Grants => grants::list()?,
        Commands::Revoke { token, all } => {
            let token = if all {
                None
            } else {
                Some(ask(token, "凭证 token: ")?)
            };
            grants::revoke(&project, token.as_deref(), all)?;
        }
        Commands::Tag { entry, tags } => {
            let id = role(&project, entry.identity, handoff)?;
            let title = ask(entry.title, "条目标题: ")?;
            let tags = match tags {
                Some(tags) => tags,
                None => ui::input("标签（; 分隔，Enter 清空）: ")?,
            };
            maintenance::tag(&project, &id, &title, &tags, &session)?;
        }
    }
    Ok(())
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    let mut handoff = None;
    let result = execute(cli, &mut handoff);
    let synced = handoff.map_or(Ok(()), syncthing::Handoff::finish);
    match (result, synced) {
        (Err(error), Err(sync)) => Err(anyhow::anyhow!("{error}；{sync}")),
        (Err(error), _) | (_, Err(error)) => Err(error),
        _ => Ok(()),
    }
}

fn main() {
    if let Err(error) = run() {
        let message = error.to_string();
        eprintln!("{}", ui::color(&ui::clean(&message), "31"));
        std::process::exit(if message == "已取消" { 130 } else { 1 });
    }
}
