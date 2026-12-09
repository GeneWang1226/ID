use crate::vault::Secret;
use anyhow::{Result, bail, ensure};
use crossterm::{
    cursor,
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind,
        KeyModifiers,
    },
    execute,
    terminal::{self, Clear, ClearType, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::{
    cell::Cell,
    io::{self, IsTerminal, Write},
    time::Duration,
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
use zeroize::Zeroizing;

pub fn require_terminal() -> Result<()> {
    ensure!(
        io::stdin().is_terminal() && io::stdout().is_terminal(),
        "此操作需要交互终端；拒绝向文件或管道输出密码"
    );
    Ok(())
}
pub fn clean(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
pub fn color(text: &str, code: &str) -> String {
    if io::stdout().is_terminal()
        && std::env::var_os("NO_COLOR").is_none()
        && std::env::var("TERM").unwrap_or_default() != "dumb"
    {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_owned()
    }
}
pub fn clip(text: &str, columns: usize) -> String {
    let text = clean(text);
    if text.width() <= columns {
        return text;
    }
    let mut result = String::new();
    let mut used = 0;
    for c in text.chars() {
        let n = c.width().unwrap_or(0);
        if used + n > columns.saturating_sub(1) {
            break;
        }
        result.push(c);
        used += n;
    }
    if columns > 0 {
        result.push('…');
    }
    result
}
pub fn wrap(text: &str, columns: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        let mut used = 0;
        for c in clean(paragraph).chars() {
            let n = c.width().unwrap_or(0);
            if !line.is_empty() && used + n > columns.max(1) {
                lines.push(std::mem::take(&mut line));
                used = 0;
            }
            line.push(c);
            used += n;
        }
        lines.push(line);
    }
    lines
}

pub struct Terminal {
    alternate: bool,
    raw: bool,
}
thread_local! {
    static ALTERNATE_SCREEN: Cell<bool> = const { Cell::new(false) };
    static ENGLISH: Cell<bool> = const { Cell::new(false) };
}
pub fn set_english(value: bool) {
    ENGLISH.set(value);
}
pub fn english() -> bool {
    ENGLISH.get()
}
pub fn text<'a>(zh: &'a str, en: &'a str) -> &'a str {
    if english() { en } else { zh }
}
pub fn is_fullscreen() -> bool {
    ALTERNATE_SCREEN.get()
}
impl Terminal {
    pub fn new(alternate: bool) -> Result<Self> {
        require_terminal()?;
        let raw = !terminal::is_raw_mode_enabled()?;
        if raw {
            terminal::enable_raw_mode()?;
        }
        let alternate = alternate && !ALTERNATE_SCREEN.get();
        let guard = Self { alternate, raw };
        if alternate {
            execute!(io::stdout(), EnterAlternateScreen, cursor::Hide)?;
            ALTERNATE_SCREEN.set(true);
        }
        Ok(guard)
    }
}
impl Drop for Terminal {
    fn drop(&mut self) {
        if self.alternate {
            let _ = execute!(io::stdout(), cursor::Show, LeaveAlternateScreen);
            ALTERNATE_SCREEN.set(false);
        }
        if self.raw {
            let _ = terminal::disable_raw_mode();
        }
    }
}
pub fn key(timeout: Duration) -> Result<Option<event::KeyEvent>> {
    if event::poll(timeout)?
        && let Event::Key(k) = event::read()?
        && k.kind != KeyEventKind::Release
    {
        return Ok(Some(normalize_key(k)));
    }
    Ok(None)
}
fn normalize_key(mut key: event::KeyEvent) -> event::KeyEvent {
    // SSH 终端的退格可能是 BS（Ctrl+H）、DEL，或扩展键盘协议中的控制字符。
    if matches!(key.code, KeyCode::Char('\x08' | '\x7f'))
        || matches!(key.code, KeyCode::Char('h' | 'H'))
            && key.modifiers.contains(KeyModifiers::CONTROL)
    {
        key.code = KeyCode::Backspace;
        key.modifiers.remove(KeyModifiers::CONTROL);
    }
    key
}
pub fn cancelled(key: event::KeyEvent) -> bool {
    key.code == KeyCode::Esc
        || key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)
}
pub fn draw(lines: &[String]) -> Result<()> {
    execute!(io::stdout(), cursor::MoveTo(0, 0), Clear(ClearType::All))?;
    print!("{}", lines.join("\r\n"));
    io::stdout().flush()?;
    Ok(())
}
pub fn choose(title: &str, choices: &[String]) -> Result<Option<usize>> {
    choose_from(title, choices, 0)
}
pub fn choose_from(title: &str, choices: &[String], selected: usize) -> Result<Option<usize>> {
    if choices.is_empty() {
        return Ok(None);
    }
    let terminal = Terminal::new(true)?;
    if !terminal.alternate {
        execute!(io::stdout(), cursor::Hide)?;
    }
    let mut selected = selected.min(choices.len() - 1);
    let choice = loop {
        let (w, h) = terminal::size()?;
        let page = (h as usize).saturating_sub(5).max(1);
        let start = selected / page * page;
        let mut lines = vec![color(&clip(title, w as usize), "1;36"), String::new()];
        for (i, label) in choices.iter().enumerate().skip(start).take(page) {
            let text = format!(
                "{} {}",
                if i == selected { "›" } else { " " },
                clip(label, (w as usize).saturating_sub(2))
            );
            lines.push(if i == selected {
                color(&text, "1;36")
            } else {
                text
            });
        }
        lines.push(color(
            &clip(
                text(
                    "↑↓ 选择  Enter 确认  q 返回",
                    "↑↓ Select  Enter Confirm  q Back",
                ),
                w as usize,
            ),
            "2",
        ));
        draw(&lines)?;
        if let Some(k) = key(Duration::from_millis(200))? {
            match k.code {
                _ if cancelled(k) => break None,
                KeyCode::Char('q') => break None,
                KeyCode::Up | KeyCode::Char('k') => {
                    selected = (selected + choices.len() - 1) % choices.len()
                }
                KeyCode::Down | KeyCode::Char('j') => selected = (selected + 1) % choices.len(),
                KeyCode::Enter => break Some(selected),
                _ => {}
            }
        }
    };
    if !terminal.alternate {
        execute!(io::stdout(), cursor::MoveTo(0, 0), Clear(ClearType::All))?;
    }
    Ok(choice)
}
pub fn confirm(title: &str) -> Result<bool> {
    Ok(choose(
        title,
        &[
            text("取消", "Cancel").into(),
            text("确认", "Confirm").into(),
        ],
    )? == Some(1))
}

pub fn input(prompt: &str) -> Result<String> {
    require_terminal()?;
    let _terminal = Terminal::new(false)?;
    print!("{}", clean(prompt));
    io::stdout().flush()?;
    let mut result = String::new();
    loop {
        if let Some(k) = key(Duration::from_millis(200))? {
            match k.code {
                _ if cancelled(k) => {
                    print!("\r\n");
                    bail!("已取消");
                }
                KeyCode::Enter => {
                    print!("\r\n");
                    return Ok(result);
                }
                KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                    result.push(c);
                    print!("{c}");
                    io::stdout().flush()?;
                }
                KeyCode::Backspace => {
                    if let Some(c) = result.pop() {
                        for _ in 0..c.width().unwrap_or(0) {
                            print!("\x08 \x08");
                        }
                        io::stdout().flush()?;
                    }
                }
                _ => {}
            }
        }
    }
}

pub fn secret(prompt: &str) -> Result<Secret> {
    secret_input(prompt, false)
}
pub fn secret_lines(prompt: &str) -> Result<Secret> {
    secret_input(prompt, true)
}
fn secret_input(prompt: &str, multiline: bool) -> Result<Secret> {
    require_terminal()?;
    let _terminal = Terminal::new(false)?;
    struct PasteGuard(bool);
    impl Drop for PasteGuard {
        fn drop(&mut self) {
            if self.0 {
                let _ = execute!(io::stdout(), DisableBracketedPaste);
            }
        }
    }
    let _paste = PasteGuard(multiline);
    if multiline {
        execute!(io::stdout(), EnableBracketedPaste)?;
    }
    let fullscreen = is_fullscreen();
    if fullscreen {
        execute!(io::stdout(), cursor::Hide)?;
    } else {
        print!("{}", clean(prompt));
        io::stdout().flush()?;
    }
    let mut result = Secret::empty();
    let mut size = None;
    loop {
        if fullscreen {
            let current = terminal::size()?;
            if size != Some(current) {
                let (lines, _) = secret_frame(prompt, current.0, current.1);
                draw(&lines)?;
                size = Some(current);
                secret_mask(&result, current)?;
            }
        }
        let previous_length = result.bytes().len();
        if event::poll(Duration::from_millis(200))? {
            match event::read()? {
                Event::Paste(value) if multiline => {
                    let value = Zeroizing::new(value);
                    let mut chars = value.chars().peekable();
                    while let Some(c) = chars.next() {
                        let c = if c == '\r' {
                            if chars.peek() == Some(&'\n') {
                                chars.next();
                            }
                            '\n'
                        } else {
                            c
                        };
                        ensure!(
                            !c.is_control() || matches!(c, '\n' | '\t'),
                            "内容包含控制字符，未保存"
                        );
                        let mut encoded = Zeroizing::new([0; 4]);
                        result.push(c.encode_utf8(&mut *encoded).as_bytes())?;
                    }
                }
                Event::Key(k) if k.kind != KeyEventKind::Release => {
                    let k = normalize_key(k);
                    match k.code {
                        _ if cancelled(k) => {
                            if fullscreen {
                                draw(&[])?;
                            } else {
                                print!("\r\n");
                            }
                            bail!("已取消");
                        }
                        KeyCode::Enter => {
                            if fullscreen {
                                draw(&[])?;
                            } else {
                                print!("\r\n");
                            }
                            return Ok(result);
                        }
                        KeyCode::Char('u') if k.modifiers.contains(KeyModifiers::CONTROL) => {
                            result = Secret::empty();
                        }
                        KeyCode::Char(c) if !k.modifiers.contains(KeyModifiers::CONTROL) => {
                            let mut encoded = Zeroizing::new([0; 4]);
                            result.push(c.encode_utf8(&mut *encoded).as_bytes())?;
                        }
                        KeyCode::Backspace => result.pop_char(),
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        if fullscreen && previous_length != result.bytes().len() {
            secret_mask(&result, size.unwrap())?;
        }
    }
}

fn secret_frame(prompt: &str, width: u16, height: u16) -> (Vec<String>, Option<(u16, u16, usize)>) {
    if width < 24 || height < 9 {
        return (vec![clip("请扩大终端，Esc 取消", width as usize)], None);
    }
    let columns = (width as usize - 4).min(60);
    let inner = columns - 4;
    let left = (width as usize - columns) / 2;
    let top = (height as usize - 7) / 2;
    let row = |text: &str| {
        let text = clip(text, inner);
        format!(
            "{}│ {text}{} │",
            " ".repeat(left),
            " ".repeat(inner - text.width())
        )
    };
    let border = |start: char, end: char| {
        color(
            &format!(
                "{}{start}{}{end}",
                " ".repeat(left),
                "─".repeat(columns - 2)
            ),
            "36",
        )
    };
    let mut lines = vec![color("ID  /  安全输入", "1;36")];
    lines.resize(top, String::new());
    lines.extend([
        border('╭', '╮'),
        color(&row(prompt.trim()), "1"),
        row(""),
        row("› "),
        row(""),
        color(&row("Enter 确认  Esc 取消  Ctrl+U 清空"), "2"),
        border('╰', '╯'),
    ]);
    (lines, Some(((left + 2) as u16, (top + 3) as u16, inner)))
}

fn secret_mask(secret: &Secret, size: (u16, u16)) -> Result<()> {
    if let (_, Some((column, row, width))) = secret_frame("", size.0, size.1) {
        // 按 Unicode 字符计数，中文和 emoji 不按 UTF-8 字节数重复回显。
        let count = std::str::from_utf8(secret.bytes())?.chars().count();
        let text = format!("› {}", "•".repeat(count.min(width.saturating_sub(2))));
        execute!(io::stdout(), cursor::MoveTo(column, row))?;
        print!(
            "{}",
            color(&format!("{text}{}", " ".repeat(width - text.width())), "36")
        );
        io::stdout().flush()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cjk_wrap_and_clip_never_inject_controls() {
        assert_eq!(clip("中文abc", 5), "中文…");
        assert_eq!(wrap("中文\nabc", 3), vec!["中", "文", "abc"]);
        assert!(!clip("x\x1b[2J", 20).contains('\x1b'));
        assert!(
            wrap("备注".repeat(30).as_str(), 17)
                .iter()
                .all(|line| line.width() <= 17)
        );
    }

    #[test]
    fn secret_dialog_fits_resized_terminals_without_secret_values() {
        for (width, height) in [(8, 4), (24, 9), (40, 12), (100, 30)] {
            let (lines, position) = secret_frame("主密码:\x1b[2J", width, height);
            assert!(lines.len() <= height as usize);
            // NO_COLOR is not needed in unit tests: stdout is a pipe.
            assert!(lines.iter().all(|line| line.width() <= width as usize));
            assert!(!lines.join("").contains('\x1b'));
            if let Some((column, row, inner)) = position {
                assert!((row as usize) < lines.len());
                assert!(column as usize + inner < width as usize);
                assert!(inner >= "› ".width());
            }
        }
    }

    #[test]
    fn backspace_normalization_preserves_other_keys_and_repeat_events() {
        for code in [
            KeyCode::Char('h'),
            KeyCode::Char('H'),
            KeyCode::Char('\x08'),
            KeyCode::Char('\x7f'),
        ] {
            let mut key = event::KeyEvent::new(code, KeyModifiers::CONTROL);
            key.kind = KeyEventKind::Repeat;
            let key = normalize_key(key);
            assert_eq!(key.code, KeyCode::Backspace);
            assert_eq!(key.kind, KeyEventKind::Repeat);
            assert!(!key.modifiers.contains(KeyModifiers::CONTROL));
        }
        let literal = event::KeyEvent::new(KeyCode::Char('h'), KeyModifiers::NONE);
        assert_eq!(normalize_key(literal), literal);
        let left = event::KeyEvent::new(KeyCode::Left, KeyModifiers::NONE);
        assert_eq!(normalize_key(left), left);
    }
}
