# Maintenance and operations

## Install and check

Install Rust 1.89+, GNU Make, and KeePassXC. Then run:

```sh
make build
make check
```

`make check` verifies repository rules, local permissions, ignored paths, and identity-directory health. It does not decrypt vaults.

## Backups and migration

```sh
make backup
make organize id=example
```

`make organize` previews and confirms migration from older project groups such as `Passwords/ID`, old `ID_info`, `ID_emails`, and `ID/账号`. It preserves UUIDs, protected fields, passwords, attachments, and history, creates an encrypted backup before writing, and aborts on conflicts. It does not delete empty groups or `Passwords`.

It also uses the same presets as `make new` and `make init`, filling missing fields and translating built-in titles/fields into the current settings language. Existing custom titles and data are retained; translation collisions abort the save. Explicit login emails and phones are deduplicated into reusable sources with UUID links after preview and confirmation. Ambiguous matches require local selection; source creation never copies account passwords. Cancellation writes nothing, and repeated organization is idempotent. See the [guide](guide.md) for local link editing and extraction rules.

`make init id=example` is the explicit initializer for an existing vault. It uses the language from `make settings`; `lang=en`, `lang=zh-CN`, or `lang=select` overrides it. It creates missing profile dimensions and phone presets, and safely renames the project's built-in fields and titles when the target language has no conflicting entry. User values, passwords, attachments, protected fields, and UUIDs are retained.

New vaults use a first-level `ID` group with localized profile entries in `ID_info`, separate phone/contact entries in `ID_contacts`, and account, email, and event groups. The language selected in `make settings` is applied to new preset titles and fields; use `make init` to migrate the built-in presets in an existing vault.

## Syncthing

Use `make settings` to configure optional local Syncthing handoff checks. The API key is stored in local secret configuration. Before opening or changing a vault, ID can wait for the selected device to hold the complete matching KDBX version. A timeout, conflict, or offline peer stops the operation instead of claiming success.

Use `make doctor id=example` for a read-only scan. `make doctor id=example fix=1` can archive confirmed encrypted conflict copies after local confirmation. It does not merge copies or delete unknown files.

## Sensitive data

Passwords and protected fields are entered locally and never sent to AI services or written to logs. Do not put KDBX files, backups, exports, logs, or secret configuration under Git. See the Chinese guide for the full terminal and attachment workflows.
