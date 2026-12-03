use crate::{
    Project,
    store::{self, Item, Record, Store},
    ui,
    vault::Session,
};
use anyhow::{Result, ensure};
use crossterm::{event::KeyCode, terminal};
use std::{collections::BTreeMap, time::Duration};
use unicode_width::UnicodeWidthStr;

#[derive(Default)]
struct Browser {
    page: usize,
    selected: usize,
    expanded: bool,
    offset: usize,
}
enum Action {
    Exit,
    Reload,
    Filter(String),
    Dimension,
    New,
    Lock,
    Record(usize, char),
}
fn batches(records: &[Record], height: usize) -> Vec<std::ops::Range<usize>> {
    let mut ranges = Vec::new();
    let mut start = 0;
    let mut cost = 0;
    let mut group = String::new();
    for (i, row) in records.iter().enumerate() {
        let label = row.group();
        let needed = if label == group { 1 } else { 4 };
        if i > start && cost + needed > height.saturating_sub(8) {
            ranges.push(start..i);
            start = i;
            cost = 0;
            group.clear();
        }
        cost += if label == group { 1 } else { 4 };
        group = label;
    }
    ranges.push(start..records.len());
    ranges
}
fn cell(value: &str, size: usize) -> String {
    let value = ui::clip(value, size);
    let pad = size.saturating_sub(value.width());
    format!("{value}{}", " ".repeat(pad))
}
fn render(
    records: &[Record],
    items: &[Item],
    selected: usize,
    expanded: bool,
    width: usize,
    english: bool,
) -> (Vec<String>, usize) {
    let mut body = Vec::new();
    let mut group = String::new();
    let mut position = 0;
    for (i, row) in records.iter().enumerate() {
        let label = row.group();
        if label != group {
            if !body.is_empty() {
                body.push(String::new());
            }
            body.push(ui::color(&ui::clip(&label, width), "1"));
            body.push(ui::color(
                &ui::clip(
                    if row.kind() == "account" {
                        if english {
                            "  Account               Login / email              Password    Note"
                        } else {
                            "  账号                  登录名 / 邮箱              密码        备注"
                        }
                    } else {
                        if english {
                            "  Name                  Content                   Note"
                        } else {
                            "  名称                  内容                      备注"
                        }
                    },
                    width,
                ),
                "2",
            ));
            group = label;
        }
        let content = if width < 60 {
            format!(
                "{}  {}",
                ui::clip(
                    &format!("{} {}", row.item.glyph(), row.item.name()),
                    width.saturating_sub(16)
                ),
                ui::color(
                    if english && row.status == "已设置" {
                        "Set"
                    } else if english {
                        "Empty"
                    } else {
                        &row.status
                    },
                    if row.status == "已设置" {
                        "32"
                    } else {
                        "33"
                    }
                )
            )
        } else {
            let item = &row.item;
            if row.kind() == "account" {
                format!(
                    "{}  {}  {}  {}",
                    cell(&format!("{} {}", item.glyph(), item.name()), 20),
                    cell(item.username(items), width.saturating_sub(58).min(48)),
                    ui::color(
                        &cell(
                            if english && row.status == "已设置" {
                                "Set"
                            } else if english {
                                "Empty"
                            } else {
                                &row.status
                            },
                            10,
                        ),
                        if row.status == "已设置" {
                            "32"
                        } else {
                            "33"
                        }
                    ),
                    ui::clip(&item.remark(), 20)
                )
            } else {
                format!(
                    "{}  {}  {}",
                    cell(&format!("{} {}", item.glyph(), item.key), 20),
                    cell(
                        &if item.category == "info" {
                            if english {
                                format!("{} fields", item.fields.len())
                            } else {
                                format!("{} 个字段", item.fields.len())
                            }
                        } else {
                            item.value.clone()
                        },
                        width.saturating_sub(46).min(60)
                    ),
                    ui::clip(&item.remark(), 20)
                )
            }
        };
        if i == selected {
            position = body.len();
            body.push(format!("{} {content}", ui::color("›", "1;36")));
        } else {
            body.push(format!("  {content}"));
        }
        if i == selected && expanded {
            body.push(ui::color(
                if english {
                    "    ┌ Details"
                } else {
                    "    ┌ 详情"
                },
                "2",
            ));
            for (label, value) in row.details(items) {
                body.push(ui::color(
                    &format!("    {}", ui::clip(&label, width.saturating_sub(4))),
                    "36",
                ));
                for line in ui::wrap(
                    if value.is_empty() { "—" } else { &value },
                    width.saturating_sub(8),
                ) {
                    body.push(format!("      {line}"));
                }
            }
            body.push(ui::color("    └", "2"));
        }
    }
    if records.is_empty() {
        body.push(ui::color(
            if english {
                "  No records"
            } else {
                "  暂无记录"
            },
            "2",
        ));
    }
    (body, position)
}
impl Browser {
    fn choose(
        &mut self,
        identity: &str,
        view: &str,
        records: &[Record],
        items: &[Item],
    ) -> Result<Action> {
        let _terminal = ui::Terminal::new(true)?;
        let english = ui::english();
        let mut follow = true;
        loop {
            let (w, h) = terminal::size()?;
            let (width, height) = (w as usize, h as usize);
            if width < 30 || height < 12 {
                ui::draw(&[ui::clip(
                    ui::text("请扩大终端，q 退出", "Enlarge the terminal; q quits"),
                    width,
                )])?;
            } else {
                let pages = batches(records, height);
                self.page = self.page.min(pages.len() - 1);
                let current = &records[pages[self.page].clone()];
                self.selected = self.selected.min(current.len().saturating_sub(1));
                let mut lines = vec![
                    ui::color(
                        &ui::clip(
                            &format!(
                                "ID  /  {}  /  {identity}",
                                ui::text("身份管理", "Identity manager")
                            ),
                            width,
                        ),
                        "1;36",
                    ),
                    String::new(),
                    [
                        ("all", ui::text("全部", "All")),
                        ("account", ui::text("账号", "Accounts")),
                        ("contact", ui::text("联系方式", "Contacts")),
                        ("email", ui::text("邮箱", "Email")),
                        ("password", ui::text("密码", "Passwords")),
                        ("info", ui::text("个人信息", "Profile")),
                    ]
                    .iter()
                    .map(|(key, label)| ui::color(label, if *key == view { "1;36" } else { "2" }))
                    .collect::<Vec<_>>()
                    .join("   "),
                    String::new(),
                ];
                let (body, position) =
                    render(current, items, self.selected, self.expanded, width, english);
                let available = height - 8;
                if follow {
                    self.offset = if self.expanded {
                        position.saturating_sub(2)
                    } else {
                        0
                    };
                    follow = false;
                }
                self.offset = self.offset.min(body.len().saturating_sub(available));
                lines.extend(body.into_iter().skip(self.offset).take(available));
                lines.push(ui::color(
                    &format!(
                        "{} {}/{} · {} {}",
                        if english { "Page" } else { "第" },
                        self.page + 1,
                        pages.len(),
                        records.len(),
                        if english { "records" } else { "条" }
                    ),
                    "2",
                ));
                lines.push(ui::color(
                    &ui::clip(
                        if self.expanded {
                            if english {
                                "↑↓ Select  ←→ Page  PgUp/PgDn Scroll  Enter Collapse"
                            } else {
                                "↑↓ 选择  ←→ 翻页  PgUp/PgDn 滚动  Enter 收起"
                            }
                        } else {
                            if english {
                                "↑↓ Select  ←→/PgUp/PgDn Page  Enter Expand"
                            } else {
                                "↑↓ 选择  ←→/PgUp/PgDn 翻页  Enter 展开"
                            }
                        },
                        width,
                    ),
                    "2",
                ));
                lines.push(if self.expanded {
                    format!(
                        "{}{}",
                        ui::color(
                            if english {
                                "c Fields  g Logins  e Edit  o Actions  f Delete field  "
                            } else {
                                "c 字段  g 登录方式  e 修改  o 操作  f 删字段  "
                            },
                            "2",
                        ),
                        ui::color(
                            if english { "x Delete entry  q Quit" } else { "x 删整条  q 退出" },
                            "31",
                        )
                    )
                } else {
                    ui::color(
                        &ui::clip(
                            if english {
                                "1 All  2 Accounts  3 Contacts  4 Email  5 Passwords  6 Profile  n New  d Dimension  r Reload  l Lock  q Quit"
                            } else {
                                "1 全部  2 账号  3 联系方式  4 邮箱  5 密码  6 信息  n 新增  d 维度  r 刷新  l 锁定  q 退出"
                            },
                            width,
                        ),
                        "2",
                    )
                });
                ui::draw(&lines)?;
            }
            if let Some(k) = ui::key(Duration::from_millis(200))? {
                if ui::cancelled(k) || k.code == KeyCode::Char('q') {
                    return Ok(Action::Exit);
                }
                let pages = batches(records, height);
                self.page = self.page.min(pages.len() - 1);
                let current = &records[pages[self.page].clone()];
                match k.code {
                    KeyCode::Char(c @ '1'..='6') => {
                        self.page = 0;
                        self.selected = 0;
                        self.expanded = false;
                        return Ok(Action::Filter(
                            ["all", "account", "contact", "email", "password", "info"]
                                [(c as u8 - b'1') as usize]
                                .into(),
                        ));
                    }
                    KeyCode::Char('r') => return Ok(Action::Reload),
                    KeyCode::Char('n') => return Ok(Action::New),
                    KeyCode::Char('l') => return Ok(Action::Lock),
                    KeyCode::Char('d') => return Ok(Action::Dimension),
                    KeyCode::Enter if !current.is_empty() => {
                        self.expanded = !self.expanded;
                        follow = true;
                    }
                    KeyCode::Char(c @ ('e' | 'o' | 'f' | 'x' | 'c' | 'g'))
                        if self.expanded && !current.is_empty() =>
                    {
                        return Ok(Action::Record(pages[self.page].start + self.selected, c));
                    }
                    KeyCode::Delete if self.expanded && !current.is_empty() => {
                        return Ok(Action::Record(pages[self.page].start + self.selected, 'x'));
                    }
                    KeyCode::PageDown if self.expanded => {
                        self.offset += height.saturating_sub(10).max(1)
                    }
                    KeyCode::PageUp if self.expanded => {
                        self.offset = self.offset.saturating_sub(height.saturating_sub(10).max(1))
                    }
                    KeyCode::Right | KeyCode::PageDown => {
                        self.page = (self.page + 1).min(pages.len() - 1);
                        self.selected = 0;
                        self.expanded = false;
                        follow = true;
                    }
                    KeyCode::Left | KeyCode::PageUp => {
                        self.page = self.page.saturating_sub(1);
                        self.selected = 0;
                        self.expanded = false;
                        follow = true;
                    }
                    KeyCode::Down => {
                        if self.selected + 1 < current.len() {
                            self.selected += 1;
                        } else if self.page + 1 < pages.len() {
                            self.page += 1;
                            self.selected = 0;
                        }
                        self.expanded = false;
                        follow = true;
                    }
                    KeyCode::Up => {
                        if self.selected > 0 {
                            self.selected -= 1;
                        } else if self.page > 0 {
                            self.page -= 1;
                            self.selected = usize::MAX;
                        }
                        self.expanded = false;
                        follow = true;
                    }
                    _ => {}
                }
            }
        }
    }
}

pub fn manage(
    project: &Project,
    identity: &str,
    mut view: String,
    mut category: String,
    session: &Session,
    mut focus: Option<String>,
) -> Result<()> {
    let _terminal = ui::Terminal::new(true)?;
    let store = Store::open(project, identity, session)?;
    let mut browser = Browser::default();
    loop {
        let items = store.items(identity)?;
        let records = store::records(&items, &BTreeMap::new(), &view, &category);
        if let Some(id) = focus.take() {
            let height = terminal::size()?.1 as usize;
            if let Some(index) = records.iter().position(|record| record.item.id == id) {
                let pages = batches(&records, height);
                browser.page = pages
                    .iter()
                    .position(|page| page.contains(&index))
                    .unwrap_or(0);
                browser.selected = index - pages[browser.page].start;
                browser.expanded = true;
                browser.offset = 0;
            }
        }
        let action = browser.choose(identity, &view, &records, &items)?;
        if matches!(action, Action::Exit) {
            return Ok(());
        }
        let operation = (|| -> Result<()> {
            match action {
                Action::Exit => return Ok(()),
                Action::Reload => {}
                Action::Lock => {
                    session.lock();
                    ui::input(ui::text(
                        "已锁定，回车重新解锁: ",
                        "Locked; press Enter to unlock: ",
                    ))?;
                }
                Action::Filter(next) => view = next,
                Action::New => new_record(&store)?,
                Action::Dimension => {
                    let mut categories = vec![String::new()];
                    for f in items.iter().flat_map(|i| &i.fields) {
                        if !f.category.is_empty() && !categories.contains(&f.category) {
                            categories.push(f.category.clone());
                        }
                    }
                    let labels = categories
                        .iter()
                        .map(|c| {
                            if c.is_empty() {
                                ui::text("全部维度", "All dimensions").into()
                            } else {
                                store::category_label(c).into()
                            }
                        })
                        .collect::<Vec<_>>();
                    if let Some(i) = ui::choose(ui::text("选择维度", "Select dimension"), &labels)?
                    {
                        category = categories[i].clone();
                        view = "info".into();
                        browser = Browser::default();
                    }
                }
                Action::Record(index, mut key) => {
                    let item = &records[index].item;
                    if key == 'o' {
                        let mut choices = vec![
                            ui::text("编辑备注", "Edit note"),
                            ui::text("编辑字段", "Edit field"),
                            ui::text("添加字段", "Add field"),
                            ui::text("设置密码", "Set password"),
                            ui::text("复制密码", "Copy password"),
                            ui::text("修改图标", "Change icon"),
                            ui::text("导入附件", "Import attachment"),
                            ui::text("导出附件", "Export attachment"),
                            ui::text("删除字段", "Delete field"),
                            ui::text("删除整条", "Delete entry"),
                            ui::text("取用字段", "Use field"),
                        ];
                        let mut keys = vec!['e', 'v', 'a', 'p', 'P', 'i', 't', 's', 'f', 'x', 'c'];
                        if item.category == "account" {
                            choices.push(if item.email {
                                ui::text("邮箱常用属性", "Email fields")
                            } else {
                                ui::text("归为邮箱", "Mark as email")
                            });
                            keys.push('m');
                        }
                        if matches!(item.category.as_str(), "account" | "contact") {
                            choices.push(ui::text(
                                "登录方式 / 关联账号",
                                "Login methods / linked accounts",
                            ));
                            keys.push('g');
                        }
                        let Some(i) = ui::choose(
                            &item.key,
                            &choices.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
                        )?
                        else {
                            return Ok(());
                        };
                        key = keys[i];
                    }
                    match key {
                        'g' if matches!(item.category.as_str(), "account" | "contact") => {
                            if let Some(id) = crate::logins::edit(&store, &item.id)? {
                                focus = Some(id);
                                view = "all".into();
                                category.clear();
                                browser = Browser::default();
                            }
                        }
                        'e' => {
                            let text = ui::input(ui::text(
                                "新备注（Enter 保留，- 清空）: ",
                                "New note (Enter keeps, - clears): ",
                            ))?;
                            if !text.is_empty() {
                                store.note(
                                    identity,
                                    &item.id,
                                    if text == "-" { "" } else { &text },
                                )?;
                            }
                        }
                        'a' => edit_field(&store, item, None)?,
                        'v' => {
                            let mut keys = Vec::new();
                            if matches!(item.category.as_str(), "account" | "contact") {
                                keys.push("UserName".to_owned());
                            }
                            if item.category == "account" {
                                keys.push("URL".into());
                            }
                            keys.extend(item.fields.iter().map(|f| f.name.clone()));
                            let labels = keys
                                .iter()
                                .map(|s| match s.as_str() {
                                    "UserName" => ui::text("登录名", "Username").into(),
                                    "URL" => ui::text("网址", "URL").into(),
                                    _ => s.clone(),
                                })
                                .collect::<Vec<_>>();
                            if let Some(i) =
                                ui::choose(ui::text("编辑字段", "Edit field"), &labels)?
                            {
                                edit_field(&store, item, Some(&keys[i]))?;
                            }
                        }
                        'p' if item.category == "account" => {
                            store::write_password(
                                project,
                                identity,
                                Some(&item.title()),
                                None,
                                item.password_set,
                                false,
                                session,
                            )?;
                        }
                        'P' if item.category == "account" => crate::clipboard::pass(
                            project,
                            identity,
                            Some(&item.title()),
                            "Password",
                            false,
                            session,
                        )?,
                        'c' => use_field(&store, item)?,
                        'm' if item.email => {
                            let choices = store::EMAIL_FIELDS
                                .iter()
                                .map(|(name, secret)| {
                                    format!(
                                        "{name}{}",
                                        if *secret {
                                            ui::text(" · 受保护", " · protected")
                                        } else {
                                            ""
                                        }
                                    )
                                })
                                .collect::<Vec<_>>();
                            if let Some(i) =
                                ui::choose(ui::text("邮箱常用属性", "Email fields"), &choices)?
                            {
                                edit_field(&store, item, Some(store::EMAIL_FIELDS[i].0))?;
                            }
                        }
                        'm' if item.category == "account"
                            && ui::confirm(ui::text(
                                "归为邮箱并移入 ID/ID_emails？保留已有密码、字段与附件。",
                                "Move to ID/ID_emails as an email? Existing password, fields, and attachments are kept.",
                            ))? =>
                        {
                            store.email(&item.id)?
                        }
                        'i' => {
                            let labels = store::ICONS
                                .iter()
                                .map(|(i, s)| format!("{} {s}", store::icon(*i)))
                                .collect::<Vec<_>>();
                            if let Some(i) = ui::choose(
                                ui::text(
                                    "条目图标（同步 KeePass 标准图标）",
                                    "Entry icon (KeePass standard icons)",
                                ),
                                &labels,
                            )? {
                                store.icon(&item.id, store::ICONS[i].0)?;
                            }
                        }
                        't' | 's' => attachment(&store, item, key == 't')?,
                        'f' => {
                            let mut keys = item
                                .fields
                                .iter()
                                .map(|f| f.name.clone())
                                .collect::<Vec<_>>();
                            if !item.note.is_empty() {
                                keys.push("Notes".into());
                            }
                            if let Some(i) =
                                ui::choose(ui::text("删除字段", "Delete field"), &keys)?
                                && ui::confirm(&format!(
                                    "{} {} {} {}?",
                                    ui::text("删除", "Delete"),
                                    item.key,
                                    ui::text("的", "field"),
                                    keys[i]
                                ))?
                            {
                                store.delete_field(identity, &item.id, &keys[i])?;
                            }
                        }
                        'x' if ui::confirm(&if ui::english() {
                            format!(
                                "Delete {} including password, fields, and attachments? An encrypted backup is kept.",
                                item.key
                            )
                        } else {
                            format!("删除 {} 及其密码、字段与附件？将保留加密备份。", item.key)
                        })? =>
                        {
                            store.delete(identity, &item.id)?;
                            browser.expanded = false;
                        }
                        _ => {}
                    }
                }
            }
            Ok(())
        })();
        if let Err(error) = operation {
            eprintln!("{}", ui::color(&ui::clean(&error.to_string()), "31"));
            let _ = ui::input(ui::text("回车返回 ", "Press Enter to return "));
        }
    }
}
fn use_field(store: &Store, item: &Item) -> Result<()> {
    anyhow::ensure!(
        !item.fields.is_empty(),
        ui::text(
            "此条目没有自定义字段，可在操作菜单添加",
            "This entry has no custom fields; add one from the actions menu",
        )
    );
    let choices = item
        .fields
        .iter()
        .map(|f| {
            format!(
                "{}{}",
                f.name,
                if f.value.is_none() {
                    ui::text(" · 受保护", " · protected")
                } else {
                    ""
                }
            )
        })
        .collect::<Vec<_>>();
    let Some(index) = ui::choose(ui::text("选择字段", "Select field"), &choices)? else {
        return Ok(());
    };
    let field = &item.fields[index].name;
    let Some(action) = ui::choose(
        field,
        &[
            ui::text("复制字段", "Copy field").into(),
            ui::text("临时查看", "View temporarily").into(),
        ],
    )?
    else {
        return Ok(());
    };
    crate::clipboard::pass(
        store.project,
        store.identity,
        Some(&item.title()),
        field,
        action == 1,
        store.session,
    )
}
pub fn account_form(
    store: &Store,
    title: &str,
    preferred_source: Option<&str>,
) -> Result<Option<String>> {
    let items = store.items(store.identity)?;
    ensure!(
        !items
            .iter()
            .any(|item| item.category == "account" && item.key.eq_ignore_ascii_case(title)),
        ui::text(
            "已有同名账号，未覆盖，请在管理界面编辑",
            "Account already exists; edit it in the manager"
        )
    );
    let sources = items
        .iter()
        .filter(|item| crate::logins::source_type(item).is_some())
        .collect::<Vec<_>>();
    let source = if sources.is_empty() {
        None
    } else {
        let mut choices = vec![ui::text("输入新的登录名", "Enter a new username").into()];
        choices.extend(sources.iter().map(|item| {
            format!(
                "{} · {} · {}",
                crate::logins::source_type(item).unwrap().label(),
                item.path,
                item.value
            )
        }));
        let selected = preferred_source
            .and_then(|path| sources.iter().position(|item| item.path == path))
            .map_or(0, |i| i + 1);
        let Some(i) = ui::choose_from(
            ui::text("账号登录方式", "Account login method"),
            &choices,
            selected,
        )?
        else {
            return Ok(None);
        };
        i.checked_sub(1).map(|i| sources[i].id.as_str())
    };
    let username = if source.is_none() {
        let value = ui::input(ui::text(
            "登录名 / 邮箱 / 手机号: ",
            "Username / email / phone: ",
        ))?;
        if value.trim().is_empty() {
            return Ok(None);
        }
        value
    } else {
        String::new()
    };
    let note = ui::input(ui::text("备注（可空）: ", "Note (optional): "))?;
    store
        .create_account(title, &username, &note, source)
        .map(Some)
}

fn new_record(store: &Store) -> Result<()> {
    let Some(kind) = ui::choose(
        ui::text("新增", "New"),
        &[
            ui::text("账号", "Account").into(),
            ui::text("联系方式", "Contact").into(),
            ui::text("基础信息字段", "Profile field").into(),
            ui::text("事件", "Event").into(),
            ui::text("邮箱", "Email").into(),
        ],
    )?
    else {
        return Ok(());
    };
    let name = ui::input(if kind == 1 {
        ui::text("字段名称: ", "Field name: ")
    } else {
        ui::text("名称: ", "Name: ")
    })?;
    if name.is_empty() {
        return Ok(());
    }
    if kind == 0 {
        account_form(store, &name, None)?;
        return Ok(());
    }
    if kind == 2 && store::sensitive(&name) {
        anyhow::bail!(ui::text(
            "机密请在条目内选择添加字段，使用受保护输入",
            "Add secrets from an entry's protected-field action",
        ));
    }
    let value = ui::input(if kind == 4 {
        ui::text("邮箱地址: ", "Email address: ")
    } else {
        ui::text("内容: ", "Content: ")
    })?;
    let note = ui::input(ui::text("备注: ", "Note: "))?;
    match kind {
        1 => store.put(store.identity, "contact", &name, &value, &note)?,
        4 => store.create_email(&name, &value, &note)?,
        2 => {
            let cat = ui::input(ui::text(
                "维度（例如 id-info / contact / work）: ",
                "Dimension (for example id-info / contact / work): ",
            ))?;
            store.put(
                store.identity,
                if cat.is_empty() { "id-info" } else { &cat },
                &name,
                &value,
                &note,
            )?;
        }
        _ => store.event(store.identity, &name, &format!("{value}\n{note}"))?,
    }
    Ok(())
}
fn edit_field(store: &Store, item: &Item, key: Option<&str>) -> Result<()> {
    let key = match key {
        Some(k) => k.to_string(),
        None => ui::input(ui::text("字段名称: ", "Field name: "))?,
    };
    if key.is_empty() {
        return Ok(());
    }
    anyhow::ensure!(
        item.category != "info"
            || !matches!(
                key.as_str(),
                "UserName" | "URL" | "Title" | "Password" | "Notes"
            ),
        ui::text(
            "基础信息请使用自定义字段名",
            "Profile entries must use a custom field name",
        )
    );
    let existing = item.fields.iter().find(|f| f.name == key);
    let protected = store::sensitive(&key) || existing.is_some_and(|f| f.value.is_none());
    let secret = if protected {
        true
    } else {
        let Some(kind) = ui::choose(
            ui::text("字段类型", "Field type"),
            &[
                ui::text("普通文字", "Plain text").into(),
                ui::text("受保护内容", "Protected value").into(),
            ],
        )?
        else {
            return Ok(());
        };
        kind == 1
    };
    let password = if secret {
        store.session.unlock(
            &crate::identity::vault(store.project, store.identity)?,
            true,
        )?;
        Some(ui::secret(ui::text("字段内容: ", "Field value: "))?)
    } else {
        None
    };
    let plain = if secret {
        String::new()
    } else {
        ui::input(ui::text("字段内容: ", "Field value: "))?
    };
    let value = match &password {
        Some(p) => std::str::from_utf8(p.bytes())?,
        None => &plain,
    };
    let category = if item.category == "info" {
        ui::input(if existing.is_some() {
            ui::text(
                "维度（Enter 保留，- 清空）: ",
                "Dimension (Enter keeps, - clears): ",
            )
        } else {
            ui::text("维度: ", "Dimension: ")
        })?
    } else {
        String::new()
    };
    let note = ui::input(if existing.is_some() {
        ui::text(
            "字段备注（Enter 保留，- 清空）: ",
            "Field note (Enter keeps, - clears): ",
        )
    } else {
        ui::text("字段备注: ", "Field note: ")
    })?;
    let keep = |input: String, old: &str| {
        if input == "-" {
            String::new()
        } else if input.is_empty() {
            old.into()
        } else {
            input
        }
    };
    let category = keep(
        category,
        existing.map(|f| f.category.as_str()).unwrap_or(""),
    );
    let note = keep(note, existing.map(|f| f.note.as_str()).unwrap_or(""));
    store.field(&item.id, &key, value, secret, &category, &note)
}
pub fn import_attachment(store: &Store, title: &str) -> Result<()> {
    let matches = store
        .items(store.identity)?
        .into_iter()
        .filter(|item| item.category == "account" && (item.path == title || item.key == title))
        .collect::<Vec<_>>();
    anyhow::ensure!(
        matches.len() == 1,
        ui::text(
            "找不到唯一的账号条目，请先确认完整标题或在管理界面选择",
            "No unique account entry found; confirm the full title or choose it in the manager",
        )
    );
    attachment(store, &matches[0], true)
}

fn attachment(store: &Store, item: &Item, import: bool) -> Result<()> {
    use crate::kdbx;
    let source = if import {
        let Some(path) = crate::file_picker::choose(&store.project.root)? else {
            return Ok(());
        };
        Some(path)
    } else {
        None
    };
    let vault = crate::identity::vault(store.project, store.identity)?;
    store.session.unlock(&vault, true)?;
    let _lock = kdbx::WriteLock::acquire(store.project, store.identity)?;
    let (operation, args) = if let Some(source) = source {
        anyhow::ensure!(
            source.is_file(),
            ui::text("文件不存在", "File does not exist")
        );
        let name = source
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| anyhow::anyhow!(ui::text("文件名无效", "Invalid file name")))?;
        if item.attachments.iter().any(|n| n == name)
            && !ui::confirm(ui::text(
                "覆盖同名附件？将保留加密备份。",
                "Overwrite the attachment? An encrypted backup is kept.",
            ))?
        {
            return Ok(());
        }
        kdbx::backup(store.project, store.identity)?;
        (
            "attachment-import",
            vec![
                item.title(),
                name.into(),
                source.to_string_lossy().into_owned(),
            ],
        )
    } else {
        let Some(i) = ui::choose(ui::text("导出附件", "Export attachment"), &item.attachments)?
        else {
            return Ok(());
        };
        if !ui::confirm(ui::text(
            "附件将解密写入项目 exports 目录，继续？",
            "The attachment will be decrypted into the project exports directory. Continue?",
        ))? {
            return Ok(());
        }
        let name = &item.attachments[i];
        anyhow::ensure!(
            std::path::Path::new(name)
                .file_name()
                .is_some_and(|n| n == std::ffi::OsStr::new(name)),
            "附件名称包含路径，请用 KeePassXC 导出"
        );
        let folder = store.project.root.join("exports").join(store.identity);
        store.project.contained(&folder)?;
        crate::private_dir(&folder)?;
        let target = folder.join(name);
        store.project.contained(&target)?;
        anyhow::ensure!(!target.exists(), "目标文件已存在，未覆盖");
        (
            "attachment-export",
            vec![
                item.title(),
                name.into(),
                target.to_string_lossy().into_owned(),
            ],
        )
    };
    store.session.run(&vault, operation, &args, &[])?;
    #[cfg(unix)]
    if !import {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&args[2], std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pagination_and_expansion_keep_complete_native_notes() {
        let xml = format!(
            "<KeePassFile><Root><Group><Entry><UUID>test</UUID><IconID>9</IconID><String><Key>Title</Key><Value>基础信息</Value></String><String><Key>Notes</Key><Value>{}</Value></String></Entry></Group></Root></KeePassFile>",
            "长备注\n".repeat(40)
        );
        let document = crate::kdbx::Document {
            root: crate::kdbx::parse(xml.as_bytes()).unwrap(),
            fingerprint: [0; 32],
            deletions: Vec::new(),
            original_paths: Default::default(),
            original_root_uuid: None,
            original_root_name: None,
        };
        let items = store::snapshot(&document);
        let one = store::records(&items, &BTreeMap::new(), "all", "")[0].clone();
        let records = vec![one; 40];
        let pages = batches(&records, 24);
        assert_eq!(pages.iter().map(|r| r.len()).sum::<usize>(), 40);
        let (body, _) = render(&records[..1], &items, 0, true, 40, false);
        assert_eq!(body.iter().filter(|l| l.contains("长备注")).count(), 40);
        let start = body.iter().position(|l| l.contains("┌ 详情")).unwrap();
        assert!(!body[start..].iter().any(|l| l.contains('…')));
        let (english, _) = render(&records[..1], &items, 0, true, 80, true);
        assert!(english.iter().any(|line| line.contains("Details")));
    }
}
