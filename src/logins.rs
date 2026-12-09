use crate::{
    kdbx::{Document, Node},
    store::{self, Item, Store},
    ui,
};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoginType {
    Email,
    Phone,
}
impl LoginType {
    pub fn label(self) -> &'static str {
        match self {
            Self::Email => ui::text("登录邮箱", "Login email"),
            Self::Phone => ui::text("登录手机号", "Login phone"),
        }
    }
    pub fn normalize(self, value: &str) -> Option<String> {
        let value = value.trim();
        match self {
            Self::Email if store::email_address(value) => {
                let (local, domain) = value.split_once('@')?;
                Some(format!("{local}@{}", domain.to_ascii_lowercase()))
            }
            Self::Phone => {
                let value: String = value
                    .chars()
                    .filter(|c| !matches!(c, ' ' | '-' | '(' | ')'))
                    .collect();
                let digits = value.strip_prefix('+').unwrap_or(&value);
                ((7..=15).contains(&digits.len()) && digits.bytes().all(|c| c.is_ascii_digit()))
                    .then_some(value)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginLink {
    #[serde(rename = "type")]
    pub kind: LoginType,
    pub target_uuid: String,
}

pub(crate) fn read(entry: &Node) -> Result<Vec<LoginLink>> {
    let data = entry.meta("ID.LoginLinks");
    if data.is_empty() {
        return Ok(Vec::new());
    }
    ensure!(data.len() <= 32768, "登录关联数据过大，未修改");
    let links: Vec<LoginLink> = serde_json::from_str(data)
        .map_err(|_| anyhow::anyhow!("登录关联数据无效，请在本地核对"))?;
    ensure!(links.len() <= 128, "登录关联过多，未修改");
    for link in &links {
        ensure!(
            STANDARD
                .decode(&link.target_uuid)
                .is_ok_and(|v| v.len() == 16),
            "登录关联标识无效，未修改"
        );
    }
    Ok(links)
}

pub fn source_type(item: &Item) -> Option<LoginType> {
    let kind = if item.email && item.category == "account" {
        LoginType::Email
    } else if item.phone {
        LoginType::Phone
    } else {
        return None;
    };
    kind.normalize(&item.value).map(|_| kind)
}

pub fn used_by<'a>(items: &'a [Item], target: &str) -> Vec<&'a Item> {
    items
        .iter()
        .filter(|item| {
            item.login_links
                .iter()
                .any(|link| link.target_uuid == target)
        })
        .collect()
}

pub(crate) fn link(doc: &mut Document, account: &str, target: &str) -> Result<bool> {
    let items = store::snapshot(doc);
    let owner = items
        .iter()
        .find(|item| item.id == account)
        .context("账号不存在")?;
    let source = items
        .iter()
        .find(|item| item.id == target)
        .context("登录来源不存在")?;
    ensure!(
        owner.category == "account" && owner.id != source.id,
        "只能为账号关联其他条目"
    );
    let kind = source_type(source).context("请选择已填写的邮箱或手机号条目")?;
    ensure!(
        items.iter().filter(|item| item.id == target).count() == 1,
        "来源标识重复"
    );
    let source = doc.entry_mut(target)?;
    let (key, value, category) = match kind {
        LoginType::Email => ("ID.AccountType", "email", "account"),
        LoginType::Phone => ("ID.ContactType", "phone", "contact"),
    };
    let changed = source.meta(key) != value || source.meta("ID.Kind").is_empty();
    if changed {
        source.set_meta(key, value);
        if source.meta("ID.Kind").is_empty() {
            source.set_meta("ID.Kind", category);
        }
        source.touch();
    }
    let entry = doc.entry_mut(account)?;
    let mut links = read(entry)?;
    let link = LoginLink {
        kind,
        target_uuid: target.into(),
    };
    if links.contains(&link) {
        return Ok(changed);
    }
    ensure!(links.len() < 128, "登录关联过多");
    links.push(link);
    entry.set_meta("ID.LoginLinks", &serde_json::to_string(&links)?);
    entry.touch();
    Ok(true)
}

pub(crate) fn unlink(doc: &mut Document, account: &str, target: &str) -> Result<()> {
    let entry = doc.entry_mut(account)?;
    let mut links = read(entry)?;
    links.retain(|link| link.target_uuid != target);
    entry.set_meta(
        "ID.LoginLinks",
        &if links.is_empty() {
            String::new()
        } else {
            serde_json::to_string(&links)?
        },
    );
    entry.touch();
    Ok(())
}

pub(crate) fn require_unreferenced(doc: &Document, target: &str) -> Result<()> {
    let mut owners = Vec::new();
    for (path, entry) in doc.entries() {
        if read(entry)?.iter().any(|link| link.target_uuid == target) {
            owners.push(ui::clean(&path));
        }
    }
    ensure!(
        owners.is_empty(),
        "{}\n{}",
        ui::text(
            "该条目仍被账号引用，请先在“登录方式”中解除关联：",
            "This entry is still used by these accounts; unlink their login methods first:"
        ),
        owners.join("\n")
    );
    Ok(())
}

pub(crate) fn confirm_source_change(doc: &Document, target: &str, value: &str) -> Result<()> {
    let items = store::snapshot(doc);
    let Some(source) = items.iter().find(|item| item.id == target) else {
        return Ok(());
    };
    if source.value == value {
        return Ok(());
    }
    let affected = used_by(&items, target);
    if !affected.is_empty() {
        let names = affected
            .iter()
            .map(|item| ui::clean(&item.path))
            .collect::<Vec<_>>()
            .join("\n");
        ensure!(
            ui::confirm(&format!(
                "{}\n{names}\n{}",
                ui::text(
                    "修改会影响以下账号的登录关联：",
                    "This changes login references for:"
                ),
                ui::text(
                    "不会修改网站绑定或账号默认登录名，继续？",
                    "Website bindings and default usernames are not changed. Continue?"
                )
            ))?,
            "已取消，未修改"
        );
    }
    Ok(())
}

fn candidates(item: &Item) -> BTreeSet<(LoginType, String)> {
    let mut found = BTreeSet::new();
    if item.category != "account" {
        return found;
    }
    if !item.email
        && let Some(value) = LoginType::Email.normalize(&item.value)
    {
        found.insert((LoginType::Email, value));
    }
    for field in &item.fields {
        let key = field.name.to_ascii_lowercase().replace([' ', '_', '-'], "");
        let kind = match key.as_str() {
            "登录邮箱" | "loginemail" | "signinemail" => LoginType::Email,
            "登录手机号" | "登录手机" | "登录电话" | "loginphone" | "loginmobile"
            | "signinphone" => LoginType::Phone,
            _ => continue,
        };
        if let Some(value) = field
            .value
            .as_deref()
            .and_then(|value| kind.normalize(value))
        {
            found.insert((kind, value));
        }
    }
    found
}

pub(crate) fn create_source(doc: &mut Document, kind: LoginType, value: &str) -> Result<String> {
    let value = kind.normalize(value).context("邮箱或手机号格式无效")?;
    let id = doc.add(
        &value,
        if kind == LoginType::Email {
            "email"
        } else {
            "contact"
        },
        if kind == LoginType::Email { 19 } else { 5 },
    )?;
    let entry = doc.entry_mut(&id)?;
    entry.set_field("UserName", &value, false);
    if kind == LoginType::Phone {
        entry.set_meta("ID.ContactType", "phone");
    }
    let path = doc
        .entries()
        .into_iter()
        .find(|(_, entry)| entry.value("UUID") == id)
        .context("来源不存在")?
        .0;
    ensure!(
        doc.find_path(&path)?.as_deref() == Some(&id),
        "登录来源标题冲突，原库保留"
    );
    Ok(id)
}

pub(crate) fn extract(
    doc: &mut Document,
    mut choose: impl FnMut(&Item, LoginType, &str, &[Item]) -> Result<String>,
) -> Result<usize> {
    let accounts = store::snapshot(doc);
    let phones = accounts
        .iter()
        .filter(|item| source_type(item) == Some(LoginType::Phone))
        .filter_map(|item| LoginType::Phone.normalize(&item.value))
        .chain(
            accounts
                .iter()
                .flat_map(candidates)
                .filter_map(|(kind, value)| (kind == LoginType::Phone).then_some(value)),
        )
        .collect::<BTreeSet<_>>();
    let mut changed = 0;
    for account in &accounts {
        let mut found = candidates(account);
        if account.category == "account"
            && let Some(phone) = LoginType::Phone.normalize(&account.value)
            && phones.contains(&phone)
        {
            found.insert((LoginType::Phone, phone));
        }
        for (kind, value) in found {
            if source_type(account) == Some(kind)
                && kind.normalize(&account.value).as_deref() == Some(&value)
            {
                continue;
            }
            let matches: Vec<_> = store::snapshot(doc)
                .into_iter()
                .filter(|item| {
                    source_type(item) == Some(kind)
                        && kind.normalize(&item.value).as_deref() == Some(&value)
                })
                .collect();
            let linked = matches
                .iter()
                .filter(|source| {
                    account
                        .login_links
                        .iter()
                        .any(|link| link.kind == kind && link.target_uuid == source.id)
                })
                .collect::<Vec<_>>();
            let target = match matches.as_slice() {
                [] => {
                    changed += 1;
                    create_source(doc, kind, &value)?
                }
                [source] => source.id.clone(),
                _ if linked.len() == 1 => linked[0].id.clone(),
                _ => choose(account, kind, &value, &matches)?,
            };
            ensure!(
                matches.is_empty() || matches.iter().any(|item| item.id == target),
                "请选择实际登录来源"
            );
            changed += usize::from(link(doc, &account.id, &target)?);
        }
    }
    Ok(changed)
}

pub fn related_rows(item: &Item, items: &[Item]) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    if !item.login_links_valid {
        rows.push((
            ui::text("登录方式", "Login methods").into(),
            ui::text(
                "关联数据无效，请在本地核对",
                "Invalid link data; review locally",
            )
            .into(),
        ));
    }
    for link in &item.login_links {
        let target = items
            .iter()
            .find(|item| item.id == link.target_uuid && source_type(item) == Some(link.kind));
        rows.push((
            link.kind.label().into(),
            target
                .map(|item| format!("{} · {}", item.path, item.value))
                .unwrap_or_else(|| {
                    ui::text(
                        "关联条目不存在或不再可用",
                        "Linked entry is missing or unavailable",
                    )
                    .into()
                }),
        ));
    }
    let owners = used_by(items, &item.id);
    if !owners.is_empty() {
        rows.push((
            ui::text("用于登录", "Used to sign in to").into(),
            owners
                .iter()
                .map(|item| item.path.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
        ));
    }
    rows
}

pub fn edit(store: &Store, id: &str) -> Result<Option<String>> {
    loop {
        let items = store.items(store.identity)?;
        let item = items
            .iter()
            .find(|item| item.id == id)
            .context("条目不存在")?;
        ensure!(item.login_links_valid, "登录关联数据无效，请在本地核对");
        if item.category != "account" {
            let owners = used_by(&items, id);
            let labels = owners
                .iter()
                .map(|item| item.path.clone())
                .collect::<Vec<_>>();
            return Ok(ui::choose(
                ui::text("使用此登录方式的账号", "Accounts using this login"),
                &labels,
            )?
            .map(|i| owners[i].id.clone()));
        }
        let mut labels = item
            .login_links
            .iter()
            .map(|link| {
                let label = items
                    .iter()
                    .find(|item| {
                        item.id == link.target_uuid && source_type(item) == Some(link.kind)
                    })
                    .map(|item| format!("{} · {}", item.path, item.value))
                    .unwrap_or_else(|| {
                        ui::text(
                            "关联条目不存在或不再可用",
                            "Linked entry is missing or unavailable",
                        )
                        .into()
                    });
                format!("{} · {label}", link.kind.label())
            })
            .collect::<Vec<_>>();
        let count = labels.len();
        labels.extend([
            ui::text("关联已有邮箱", "Link existing email").into(),
            ui::text("关联已有手机号", "Link existing phone").into(),
            ui::text("新建邮箱并关联", "Create and link email").into(),
            ui::text("新建手机号并关联", "Create and link phone").into(),
        ]);
        let owners = used_by(&items, id);
        if !owners.is_empty() {
            labels.push(ui::text("使用此登录方式的账号", "Accounts using this login").into());
        }
        let Some(index) = ui::choose(ui::text("登录方式", "Login methods"), &labels)? else {
            return Ok(None);
        };
        if index == count + 4 {
            let labels = owners
                .iter()
                .map(|item| item.path.clone())
                .collect::<Vec<_>>();
            return Ok(ui::choose(
                ui::text("使用此登录方式的账号", "Accounts using this login"),
                &labels,
            )?
            .map(|i| owners[i].id.clone()));
        } else if index < count {
            let link = &item.login_links[index];
            let target = &link.target_uuid;
            if let Some(action) = ui::choose(
                &labels[index],
                &[
                    ui::text("查看关联条目", "Open linked entry").into(),
                    ui::text("解除关联", "Unlink").into(),
                ],
            )? {
                if action == 0 {
                    ensure!(
                        items
                            .iter()
                            .any(|source| source.id == *target
                                && source_type(source) == Some(link.kind)),
                        ui::text(
                            "登录来源不存在或不再可用",
                            "Login source is missing or unavailable"
                        )
                    );
                    return Ok(Some(target.clone()));
                }
                if ui::confirm(ui::text(
                    "解除登录关联？不删除任何条目。",
                    "Unlink this login? Entries are kept.",
                ))? {
                    store.update(|doc| unlink(doc, id, target))?;
                }
            }
        } else {
            let kind = if (index - count) % 2 == 0 {
                LoginType::Email
            } else {
                LoginType::Phone
            };
            let candidates = items
                .iter()
                .filter(|item| item.id != id && source_type(item) == Some(kind))
                .collect::<Vec<_>>();
            let target = if index - count < 2 {
                ensure!(
                    !candidates.is_empty(),
                    ui::text(
                        "没有可关联的邮箱或手机号，请先新建来源条目",
                        "No email or phone source is available; create one first"
                    )
                );
                let labels = candidates
                    .iter()
                    .map(|item| format!("{} · {}", item.path, item.value))
                    .collect::<Vec<_>>();
                let Some(i) = ui::choose(kind.label(), &labels)? else {
                    continue;
                };
                Some(candidates[i].id.clone())
            } else {
                None
            };
            let value = if target.is_none() {
                ui::input(kind.label())?
            } else {
                String::new()
            };
            if target.is_none() && value.is_empty() {
                continue;
            }
            if !ui::confirm(ui::text(
                "保存登录关联？不修改默认登录名或密码。",
                "Save login link? Default username and password are kept.",
            ))? {
                continue;
            }
            store.update(|doc| {
                let target = if let Some(target) = &target {
                    target.clone()
                } else {
                    let value = kind.normalize(&value).context("邮箱或手机号格式无效")?;
                    let matches = store::snapshot(doc)
                        .into_iter()
                        .filter(|item| {
                            source_type(item) == Some(kind)
                                && kind.normalize(&item.value).as_deref() == Some(&value)
                        })
                        .collect::<Vec<_>>();
                    ensure!(matches.len() <= 1, "已有多个匹配条目，请选择关联已有条目");
                    if let Some(item) = matches.first() {
                        item.id.clone()
                    } else {
                        create_source(doc, kind, &value)?
                    }
                };
                link(doc, id, &target).map(|_| ())
            })?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Document {
        Document {
            root: crate::kdbx::parse(
                b"<KeePassFile><Root><Group><Name>Root</Name></Group></Root></KeePassFile>",
            )
            .unwrap(),
            fingerprint: [0; 32],
            deletions: vec![],
            original_paths: Default::default(),
            original_root_uuid: None,
            original_root_name: None,
        }
    }
    fn extract_unique(doc: &mut Document) -> Result<usize> {
        extract(doc, |_, _, _, _| {
            anyhow::bail!("ambiguous synthetic source")
        })
    }

    #[test]
    fn extraction_shares_sources_without_moving_accounts_or_copying_secrets() {
        let mut doc = fixture();
        store::put_document(&mut doc, "email", "Mail", "me@example.com", "").unwrap();
        let mail = doc.find_entry("Mail").unwrap().unwrap();
        doc.entry_mut(&mail)
            .unwrap()
            .set_field("Password", "synthetic-mail-secret", true);
        for title in ["GitHub", "Cloudflare"] {
            store::put_document(&mut doc, "account", title, "me@EXAMPLE.com", "").unwrap();
        }
        let github = doc.find_entry("GitHub").unwrap().unwrap();
        let entry = doc.entry_mut(&github).unwrap();
        entry.set_field("Password", "synthetic-site-secret", true);
        entry.set_field("登录手机号", "+1 (202) 555-0100", false);
        entry.set_field("应急邮箱", "recovery@example.com", false);
        entry.set_field("Login email", "protected@example.com", true);
        entry.set_field("SecretKey", "synthetic-private-key", true);
        entry.children.push(Node::new("Binary"));
        let mut original = entry.clone();
        original.children.retain(|node| node.name != "Times");
        let before = crate::kdbx::serialize(&original).unwrap();
        assert!(extract_unique(&mut doc).unwrap() > 0);
        let items = store::snapshot(&doc);
        assert_eq!(items.iter().filter(|item| item.email).count(), 1);
        assert_eq!(used_by(&items, &mail).len(), 2);
        let account = items.iter().find(|item| item.id == github).unwrap();
        assert!(account.path.starts_with("ID/ID_account/"));
        assert_eq!(account.value, "me@EXAMPLE.com");
        assert_eq!(account.login_links.len(), 2);
        let phone = items.iter().find(|item| item.phone).unwrap();
        assert_eq!(phone.value, "+12025550100");
        let entry = doc.entry_mut(&phone.id).unwrap();
        assert_eq!(entry.field_value("Password"), "");
        let entry = doc.entry_mut(&github).unwrap();
        let links = entry.meta("ID.LoginLinks").to_owned();
        entry.set_meta("ID.LoginLinks", "");
        let mut current = entry.clone();
        current.children.retain(|node| node.name != "Times");
        assert_eq!(
            crate::kdbx::serialize(&current).unwrap().as_slice(),
            before.as_slice()
        );
        entry.set_meta("ID.LoginLinks", &links);
        assert_eq!(
            doc.entry_mut(&mail).unwrap().field_value("Password"),
            "synthetic-mail-secret"
        );
        assert_eq!(extract_unique(&mut doc).unwrap(), 0);
    }

    #[test]
    fn numeric_usernames_recovery_fields_and_protected_values_are_not_login_sources() {
        let mut doc = fixture();
        store::put_document(
            &mut doc,
            "account",
            "WeChat",
            "13800138000",
            "mail@example.com",
        )
        .unwrap();
        let id = doc.find_entry("WeChat").unwrap().unwrap();
        let entry = doc.entry_mut(&id).unwrap();
        entry.set_field("应急手机号", "13800138000", false);
        entry.set_field("recovery_email", "restore@example.com", false);
        entry.set_field("登录邮箱", "private@example.com", true);
        assert_eq!(extract_unique(&mut doc).unwrap(), 0);
        assert_eq!(store::snapshot(&doc).len(), 1);
        assert_eq!(
            LoginType::Phone.normalize("202-555-0100"),
            Some("2025550100".into())
        );
        assert_ne!(
            LoginType::Phone.normalize("2025550100"),
            LoginType::Phone.normalize("+12025550100")
        );
    }

    #[test]
    fn ambiguous_sources_require_selection_and_remember_confirmed_links() {
        let mut doc = fixture();
        store::put_document(&mut doc, "account", "Site", "me@example.com", "").unwrap();
        for title in ["Mail one", "Mail two"] {
            store::put_document(&mut doc, "email", title, "me@example.com", "").unwrap();
        }
        assert!(extract_unique(&mut doc).is_err());
        let target = doc.find_entry("Mail two").unwrap().unwrap();
        assert_eq!(
            extract(&mut doc, |_, _, _, sources| {
                assert_eq!(sources.len(), 2);
                Ok(target.clone())
            })
            .unwrap(),
            1
        );
        assert_eq!(extract_unique(&mut doc).unwrap(), 0);
        let account = doc.find_entry("Site").unwrap().unwrap();
        assert_eq!(
            read(doc.entry_mut(&account).unwrap()).unwrap()[0].target_uuid,
            target
        );
    }

    #[test]
    fn phone_logins_reuse_explicit_sources_independently_of_account_order() {
        let mut doc = fixture();
        store::put_document(&mut doc, "account", "A", "13800138000", "").unwrap();
        store::put_document(&mut doc, "account", "Z", "username", "").unwrap();
        let owner = doc.find_entry("Z").unwrap().unwrap();
        doc.entry_mut(&owner)
            .unwrap()
            .set_field("Login phone", "138-0013-8000", false);
        assert_eq!(extract_unique(&mut doc).unwrap(), 3);
        let items = store::snapshot(&doc);
        let phone = items.iter().find(|item| item.phone).unwrap();
        assert_eq!(used_by(&items, &phone.id).len(), 2);
        assert_eq!(extract_unique(&mut doc).unwrap(), 0);
    }

    #[test]
    fn references_survive_rename_and_block_source_deletion_until_unlinked() {
        let mut doc = fixture();
        store::put_document(&mut doc, "account", "Site", "username", "").unwrap();
        let account = doc.find_entry("Site").unwrap().unwrap();
        let target = create_source(&mut doc, LoginType::Email, "me@example.com").unwrap();
        assert!(link(&mut doc, &account, &target).unwrap());
        assert!(!link(&mut doc, &account, &target).unwrap());
        assert!(require_unreferenced(&doc, &target).is_err());
        doc.entry_mut(&target)
            .unwrap()
            .set_field("Title", "Renamed mail", false);
        let items = store::snapshot(&doc);
        assert!(
            related_rows(
                items.iter().find(|item| item.id == account).unwrap(),
                &items
            )[0]
            .1
            .contains("Renamed mail")
        );
        doc.entry_mut(&target)
            .unwrap()
            .set_field("UserName", "secret@example.com", true);
        let items = store::snapshot(&doc);
        let rows = related_rows(
            items.iter().find(|item| item.id == account).unwrap(),
            &items,
        );
        assert!(!format!("{rows:?}").contains("secret@example.com"));
        unlink(&mut doc, &account, &target).unwrap();
        assert!(require_unreferenced(&doc, &target).is_ok());
        assert!(link(&mut doc, &account, &target).is_err());
        store::put_document(&mut doc, "contact", "电话号码", "13800138000", "").unwrap();
        let phone = doc.find_entry("电话号码").unwrap().unwrap();
        link(&mut doc, &account, &phone).unwrap();
        doc.entry_mut(&phone)
            .unwrap()
            .set_field("Title", "Private contact", false);
        let items = store::snapshot(&doc);
        assert_eq!(
            source_type(items.iter().find(|item| item.id == phone).unwrap()),
            Some(LoginType::Phone)
        );
        let external =
            create_source(&mut fixture(), LoginType::Email, "elsewhere@example.com").unwrap();
        assert!(link(&mut doc, &account, &external).is_err());
        let entry = doc.entry_mut(&account).unwrap();
        entry.set_meta(
            "ID.LoginLinks",
            r#"[{"type":"email","target_uuid":"invalid"}]"#,
        );
        assert!(read(entry).is_err());
        assert!(link(&mut doc, &account, &external).is_err());
        assert!(
            !store::snapshot(&doc)
                .iter()
                .find(|item| item.id == account)
                .unwrap()
                .login_links_valid
        );
    }
}
