# User guide

## Requirements

ID currently targets Linux and needs Rust 1.89+, GNU Make, and `keepassxc-cli`. KeePassXC remains the component that encrypts, decrypts, and merges KDBX files.

## Create and open an identity

```sh
make settings                 # choose 中文 or English
make new id=example
make ai id=example
```

Each identity has an independent master password. New vaults put `ID` at the first level and pre-create `ID_info`, `ID_contacts`, `ID_account`, `ID_emails`, and `ID_events`. `ID_info` includes profile, education, work, address, vehicle, and health entries with reusable fields. The language setting controls the local TUI, prompts, menus, AI replies, and new presets.

## Native vault layout

```text
ID/
├── ID_info
├── ID_contacts
├── ID_account
├── ID_emails
└── ID_events
```

Accounts and passwords are stored in the same entry. Phone numbers are separate contact entries so multiple numbers can be recorded. Recovery codes and API keys use protected custom fields. Attachments stay with their KeePass entry. `Passwords` is an optional user group, not a project requirement.

Accounts can link to multiple login emails and phone numbers without changing their default `UserName` or password. Expand an entry in `make manage`, then press `g` (or select login methods in the actions menu) to link, create, unlink or open a source. Email and phone entries show which accounts use them; changing a referenced value requires confirmation, and deletion is blocked until its links are removed. Links use entry UUIDs in KDBX CustomData (`ID.LoginLinks`) and survive renames within the same vault. Missing or protected sources are shown as unavailable. Third-party sign-in through WeChat, Google, or GitHub is not included.

New accounts can use an existing email or phone without a separate username. Press `n` → Account in the manager, or ask AI to record a service using an existing source; both open the same local form. Creation and linking are saved together. Passwords can stay empty and are never copied from the source. The list and AI queries show the first available source when `UserName` is empty. Add `UserName` later through the entry's edit action without removing links. These CustomData links are understood by ID; KeePassXC and browser plugins do not automatically resolve them into the native `UserName` field.

`make organize` follows the current settings language, fills missing profile presets, and previews login-source extraction before saving. It reuses known sources or creates missing entries with empty passwords. Only default email logins, explicit login-email/login-phone fields, and default logins matching known phone entries qualify. Recovery contacts, notes, protected fields, and arbitrary numeric usernames are excluded. Duplicate matches require local selection. It does not change website bindings, copy passwords, or change an account's type just because it signs in with email.

Set the KeePassXC-Browser new-credentials group to `ID/ID_account` in the extension settings. ID does not change browser-plugin configuration.

## Common operations

```sh
make manage id=example
make pass-set id=example title=GitHub
make pass id=example title=GitHub
make pass-set id=example title=Cloudflare field=RecoveryCode
make ai id=example
make organize id=example
```

AI receives local metadata for read-only queries. Passwords, master passwords, protected values, and attachment contents stay local. Use KeePassXC or the TUI for sensitive values.

## Multiple devices

Close KeePassXC and ID before switching devices. Wait until Syncthing reports the same complete KDBX version on the next device. Never edit one vault concurrently on two devices.

For migration, conflict handling, backups, permissions, and Syncthing handoff, read the [maintenance guide](maintenance.md).
