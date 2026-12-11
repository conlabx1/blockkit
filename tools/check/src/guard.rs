use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

const LOCKED_FILES: [&str; 6] = ["check", "check.cmd", "studio", "studio.cmd", "rust-toolchain.toml", "rust-toolchain"];
const LOCKED_DIRS: [&str; 6] = ["tools/check", "tools/studio", ".cargo", ".codex", ".claude", ".agents"];
const HOLDERS: [&str; 2] = ["tools", ""];
const BUILT: [&str; 2] = ["tools/check/target", "tools/studio/target"];
const WRITERS: [&str; 24] = [
    "rm", "rmdir", "unlink", "mv", "cp", "ln", "tee", "sed", "gsed", "perl", "dd", "chmod", "chown", "chflags", "xattr", "truncate", "touch", "install",
    "rsync", "ditto", "patch", "shred", "mkdir", "trash",
];
const SQUEEZERS: [&str; 10] = ["gzip", "gunzip", "bzip2", "bunzip2", "xz", "unxz", "zstd", "unzstd", "compress", "uncompress"];
const FETCHERS: [&str; 2] = ["curl", "wget"];
const FINDERS: [&str; 2] = ["find", "gfind"];
const FIND_WRITES: [&str; 9] = ["-delete", "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls"];
const FIND_RUNS: [&str; 4] = ["-exec", "-execdir", "-ok", "-okdir"];
const FIND_NAMES: [&str; 6] = ["-name", "-iname", "-path", "-ipath", "-regex", "-iregex"];
const FIND_LINKS: [&str; 3] = ["-H", "-L", "-P"];
const SAVES: [&str; 8] = ["--output", "--dump-header", "--cookie-jar", "--trace", "--stderr", "--directory-prefix", "--append-output", "--save-cookies"];
const SAVE_LETTERS: [char; 6] = ['o', 'O', 'D', 'c', 'P', 'a'];
const GIT_WRITERS: [&str; 8] = ["rm", "mv", "checkout", "restore", "apply", "clean", "init", "checkout-index"];
const PREFIXES: [&str; 19] = ["sudo", "env", "xargs", "command", "exec", "nohup", "time", "nice", "then", "do", "else", "elif", "if", "while", "until", "!", "{", "builtin", "timeout"];
const COMPOUNDS: [&str; 8] = ["for", "select", "case", "while", "until", "if", "{", "function"];
const OPENERS: [&str; 6] = ["in", "[[", "for", "<", ">", "=~"];
const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "ksh", "eval"];
const INTERPRETERS: [&str; 10] = ["python", "python3", "node", "ruby", "perl", "osascript", "swift", "php", "awk", "gawk"];
const PATH_KEYS: [&str; 6] = ["path", "file", "target", "dir", "dest", "uri"];
const COMMAND_KEYS: [&str; 3] = ["command", "cmd", "script"];
const WGET_TAKERS: &str = "oaeiBtOTwQPlARDIXU";
const CURL_TAKERS: &str = "AbcCdDeEFHKmoPQrtTuUwxXyYz";
const SQUEEZED: [&str; 5] = [".gz", ".bz2", ".xz", ".zst", ".Z"];
const HELD: [(char, char); 3] = [('{', '\u{e000}'), ('}', '\u{e001}'), (',', '\u{e002}')];
const MOST: usize = 256;
const DEEPEST: usize = 8;
const MOST_PATH_BYTES: usize = 2_000_000;

fn built(rel: &str) -> bool {
    BUILT.iter().any(|dir| rel == *dir || rel.starts_with(&format!("{dir}/")))
}

fn locked(rel: &str) -> bool {
    let nested = format!("/{rel}/");
    LOCKED_FILES.contains(&rel) || LOCKED_DIRS.iter().any(|dir| nested.contains(&format!("/{dir}/"))) && !built(rel)
}

fn locked_top(rel: &str) -> bool {
    LOCKED_FILES.contains(&rel) || LOCKED_DIRS.iter().any(|dir| rel == *dir || rel.starts_with(&format!("{dir}/"))) && !built(rel)
}

fn holds_locked(rel: &str) -> bool {
    HOLDERS.contains(&rel) || rel.ends_with("/tools")
}

fn hit_top(rel: &str) -> Option<String> {
    (locked_top(rel) || HOLDERS.contains(&rel)).then(|| rel.to_string())
}

fn glob(pattern: &[u8], text: &[u8]) -> bool {
    let patterns: Vec<&[u8]> = pattern.split(|letter| *letter == b'/').collect();
    let texts: Vec<&[u8]> = text.split(|letter| *letter == b'/').collect();
    patterns.len() == texts.len() && patterns.iter().zip(&texts).all(|(pattern, text)| part(pattern, text))
}

fn part(pattern: &[u8], text: &[u8]) -> bool {
    let hidden = text.first() == Some(&b'.');
    let (mut at, mut seen, mut star) = (0, 0, None);
    while seen < text.len() {
        match pattern.get(at) {
            Some(b'*') => {
                star = Some((at, seen));
                at += 1;
            }
            Some(&want) if want == text[seen] || want == b'?' && !(hidden && seen == 0) => {
                at += 1;
                seen += 1;
            }
            _ => match star {
                Some((back, from)) if !(hidden && from == 0) => {
                    star = Some((back, from + 1));
                    at = back + 1;
                    seen = from + 1;
                }
                _ => return false,
            },
        }
    }
    pattern[at..].iter().all(|letter| *letter == b'*')
}

fn hit(rel: &str) -> Option<String> {
    if rel.contains(['*', '?']) {
        let fixed = rel.split('/').take_while(|part| !part.contains(['*', '?'])).collect::<Vec<_>>().join("/");
        if locked(&fixed) {
            return Some(fixed);
        }
        let inside = |item: &&&str| {
            !built(rel)
                && rel.split('/').collect::<Vec<_>>().windows(item.split('/').count()).any(|window| {
                    let head = window.join("/");
                    head.contains(['*', '?']) && glob(head.as_bytes(), item.as_bytes())
                })
        };
        return LOCKED_FILES.iter().chain(LOCKED_DIRS.iter()).chain(HOLDERS.iter()).find(|item| !item.is_empty() && glob(rel.as_bytes(), item.as_bytes())).or_else(|| LOCKED_DIRS.iter().find(inside)).map(|item| item.to_string()).or_else(|| locked(rel).then(|| rel.to_string()));
    }
    (locked(rel) || holds_locked(rel)).then(|| rel.to_string())
}

fn without_heredocs(text: &str) -> Result<String, &'static str> {
    let mut out = String::new();
    let mut lines = text.lines();
    let (mut quote, mut depth, mut brace) = (None, 0, 0);
    let mut subs: Vec<usize> = Vec::new();
    while let Some(line) = lines.next() {
        out.push_str(line);
        out.push('\n');
        let mut ends = Vec::new();
        let mut escaped = false;
        let mut blank = true;
        let mut dollar = false;
        for (at, letter) in line.char_indices() {
            let after_blank = blank;
            let after_dollar = dollar;
            blank = !escaped && " \t;|&(".contains(letter);
            dollar = !escaped && letter == '$';
            if escaped {
                escaped = false;
            } else if quote == Some('\'') {
                quote = (letter != '\'').then_some('\'');
            } else if letter == '\\' {
                escaped = true;
            } else if quote == Some('"') && letter == '(' && after_dollar && !line[at + 1..].starts_with('(') {
                subs.push(0);
                quote = None;
            } else if quote == Some('"') {
                quote = (letter != '"').then_some('"');
            } else if letter == '\'' || letter == '"' {
                quote = Some(letter);
            } else if letter == '#' && after_blank {
                break;
            } else if letter == '(' && (depth > 0 || line[at + 1..].starts_with('(')) {
                depth += 1;
            } else if letter == ')' && depth > 0 {
                depth -= 1;
            } else if (letter == '(' || letter == ')') && !subs.is_empty() {
                let open = subs.len() - 1;
                match (letter, subs[open]) {
                    (')', 0) => {
                        subs.pop();
                        quote = Some('"');
                    }
                    (')', _) => subs[open] -= 1,
                    _ => subs[open] += 1,
                }
            } else if letter == '{' && line[..at].ends_with('$') {
                brace += 1;
            } else if letter == '}' && brace > 0 {
                brace -= 1;
            } else if letter == '<' && depth == 0 && brace == 0 && line[at..].starts_with("<<") && !line[..at].ends_with('<') {
                let end: String = line[at + 2..].trim_start_matches('-').trim_start().chars().take_while(|letter| !letter.is_whitespace() && !";|&<>()".contains(*letter)).collect();
                let plain = !end.contains(['\'', '"', '\\']);
                let end = end.trim_matches(['\'', '"', '\\']).to_string();
                if !end.is_empty() {
                    ends.push((end, plain));
                }
            }
        }
        for (end, plain) in ends {
            let mut ahead = lines.clone();
            if let Some(size) = ahead.position(|body| body.trim() == end) {
                if plain
                    && lines.clone().take(size).any(|body| {
                        let body = body.replace("\\\\", " ").replace("\\$", "").replace("\\`", "");
                        body.contains("$(") || body.contains('`')
                    })
                {
                    return Err("판단할 수 없는 명령 치환");
                }
                lines = ahead;
                out.push_str(&end);
                out.push('\n');
            }
        }
    }
    Ok(out)
}

type Piece = (Vec<(String, bool)>, bool, usize);

fn finish(word: &mut String, quoted: &mut bool, bare: &mut bool) -> Option<(String, bool)> {
    let bare = std::mem::take(bare);
    let quoted = std::mem::take(quoted) && !bare;
    (!word.is_empty()).then(|| (std::mem::take(word), quoted))
}

struct Held {
    piece: Piece,
    word: String,
    quoted: bool,
    bare: bool,
    quote: Option<char>,
    depth: usize,
    tick: bool,
    arith: usize,
    list: usize,
}

fn segments(text: &str) -> Result<Vec<Piece>, &'static str> {
    let mut all = vec![(Vec::new(), false, 0)];
    let mut held: Vec<Held> = Vec::new();
    let mut word = String::new();
    let mut quoted = false;
    let mut bare = false;
    let mut quote = None;
    let mut previous = ' ';
    let mut escaped = false;
    let mut comment = false;
    let (mut depth, mut ticks, mut arith) = (0, 0, 0);
    let (mut lists, mut ids, mut groups, mut list) = (vec![false], vec![0], Vec::new(), 0);
    let letters: Vec<char> = text.chars().collect();
    let kept = |letter: char| HELD.iter().find(|(real, _)| *real == letter).map_or(letter, |(_, kept)| *kept);
    for (at, &letter) in letters.iter().enumerate() {
        let before = previous;
        let after_redirect = previous == '>';
        previous = letter;
        if comment && letter != '\n' {
            continue;
        }
        comment = false;
        if escaped {
            escaped = false;
            if letter == '`' && ticks > 0 {
                return Err("판단할 수 없는 명령 치환");
            }
            if letter != '\n' {
                word.push(kept(letter));
                previous = '\0';
            } else {
                previous = '\\';
            }
            continue;
        }
        let next = letters.get(at + 1).copied();
        let tick = letter == '`';
        let opens = match quote {
            None => tick && held.last().is_none_or(|top| !top.tick) || letter == '(' && (before == '$' || before == '=' || "<>".contains(before)),
            Some('"' | '(') => tick || letter == '(' && before == '$',
            Some(_) => false,
        };
        if opens {
            let piece = all.pop().expect("segments always holds one");
            ids.pop();
            held.push(Held { piece, word: std::mem::take(&mut word), quoted: std::mem::take(&mut quoted), bare: std::mem::take(&mut bare), quote: quote.take(), depth, tick, arith, list });
            ticks += usize::from(tick);
            depth += 1;
            lists.push(false);
            list = lists.len() - 1;
            all.push((Vec::new(), ticks > 0, depth));
            ids.push(list);
            arith = 0;
            if letter == '(' && before == '$' && next == Some('(') {
                quote = Some('(');
            }
            continue;
        }
        if quote == Some('(') {
            match letter {
                '(' => arith += 1,
                ')' if arith > 1 => arith -= 1,
                ')' if next == Some(')') => quote = None,
                ')' => return Err("판단할 수 없는 명령 치환"),
                _ => {}
            }
            continue;
        }
        if quote.is_none() && held.last().is_some_and(|top| if top.tick { tick } else { letter == ')' && depth == top.depth + 1 }) {
            if word.matches("${").count() + word.matches("$\u{e000}").count() > word.matches(['}', '\u{e001}']).count() {
                return Err("판단할 수 없는 명령 치환");
            }
            let top = held.pop().expect("held is not empty");
            all.last_mut().expect("segments always holds one").0.extend(finish(&mut word, &mut quoted, &mut bare));
            all.push((Vec::new(), false, top.depth));
            all.push(top.piece);
            ids.extend([top.list, top.list]);
            word = top.word + if top.tick { "``" } else { "()" };
            (quoted, bare, quote, depth, arith, list) = (top.quoted, top.bare, top.quote, top.depth, top.arith, top.list);
            ticks -= usize::from(top.tick);
            continue;
        }
        let (segment, detached, _) = all.last_mut().expect("segments always holds one");
        if !held.is_empty() && segment.last().is_some_and(|(last, _)| last == "case") && segment.iter().rev().nth(1).is_none_or(|(word, _)| PREFIXES.contains(&word.as_str())) {
            return Err("판단할 수 없는 명령 치환");
        }
        match quote {
            Some(open) if letter == open => quote = None,
            Some('"') if letter == '\\' => escaped = true,
            Some(_) => word.push(kept(letter)),
            None if letter == '\\' => escaped = true,
            None if letter == '\'' || letter == '"' => {
                quote = Some(letter);
                quoted = true;
            }
            None if after_redirect && (letter == '|' || letter == '&') => {}
            None if before == '<' && letter == '&' => {}
            None if letter == '#' && word.is_empty() && (ticks > 0 || ")\\".contains(before)) => return Err("판단할 수 없는 # 주석"),
            None if letter == '#' && word.is_empty() && " \t\n;|&(".contains(before) => comment = true,
            None if letter == '(' && next != Some(')') && !word.ends_with(['$', '=']) && !(word.is_empty() && segment.last().is_none_or(|(last, _): &(String, bool)| OPENERS.contains(&last.as_str()) || PREFIXES.contains(&last.as_str()))) => return Err("명령 중간의 괄호"),
            None if ";|&()\n".contains(letter) => {
                segment.extend(finish(&mut word, &mut quoted, &mut bare));
                let pipe = letter == '|' && before != '|' && next != Some('|');
                let background = letter == '&' && before != '&' && next != Some('&');
                *detached |= pipe;
                match letter {
                    '(' => {
                        depth += 1;
                        groups.push(list);
                    }
                    ')' => {
                        depth = usize::saturating_sub(depth, 1);
                        list = groups.pop().unwrap_or(list);
                    }
                    _ => {}
                }
                lists[list] |= background;
                if letter == ';' || letter == '\n' || letter == '(' || background {
                    lists.push(false);
                    list = lists.len() - 1;
                }
                all.push((Vec::new(), pipe || ticks > 0, depth));
                ids.push(list);
            }
            None if letter == '>' || letter == '<' || letter.is_whitespace() => {
                segment.extend(finish(&mut word, &mut quoted, &mut bare));
                if !letter.is_whitespace() {
                    segment.push((letter.to_string(), false));
                }
            }
            None => {
                bare |= letter == '{';
                word.push(letter);
            }
        }
    }
    all.last_mut().expect("segments always holds one").0.extend(finish(&mut word, &mut quoted, &mut bare));
    if !held.is_empty() {
        return Err("판단할 수 없는 명령 치환");
    }
    Ok(all.into_iter().zip(ids).map(|((segment, detached, depth), id)| (segment, detached || lists[id], depth)).collect())
}

fn braces(word: &str) -> Option<Vec<String>> {
    let mut done = Vec::new();
    let mut todo = vec![word.to_string()];
    while let Some(word) = todo.pop() {
        if done.len() + todo.len() >= MOST {
            return None;
        }
        let Some(open) = word.find('{') else {
            done.push(word);
            continue;
        };
        let (mut depth, mut cuts, mut close) = (0, vec![open], None);
        for (at, letter) in word.char_indices().skip_while(|(at, _)| *at < open) {
            match letter {
                '{' => depth += 1,
                ',' if depth == 1 => cuts.push(at),
                '}' if depth == 1 => {
                    cuts.push(at);
                    close = Some(at);
                    break;
                }
                '}' => depth -= 1,
                _ => {}
            }
            if depth > DEEPEST {
                return None;
            }
        }
        match close {
            Some(at) => todo.extend(cuts.windows(2).map(|pair| format!("{}{}{}", &word[..open], &word[pair[0] + 1..pair[1]], &word[at + 1..]))),
            None => done.push(word),
        }
    }
    Some(done)
}

fn long(word: &str, option: &str) -> bool {
    let name = word.split('=').next().unwrap_or(word);
    name.len() > 2 && (option.starts_with(name) || name.starts_with(option))
}

fn short(word: &str, takers: &str) -> Option<char> {
    word.strip_prefix('-').filter(|rest| !rest.starts_with('-')).and_then(|rest| rest.chars().find(|letter| takers.contains(*letter)))
}

fn suffixes(address: &str) -> Vec<String> {
    let path = address.split(['?', '#']).next().unwrap_or(address);
    let parts: Vec<&str> = path.split('/').collect();
    let mut seen = BTreeSet::new();
    (0..parts.len()).map(|from| parts[from..parts.len().min(from + 3)].join("/")).filter(|candidate| seen.insert(candidate.clone())).collect()
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other),
        }
    }
    out
}

fn resolve(full: &Path) -> Option<PathBuf> {
    let ancestors: Vec<&Path> = full.ancestors().collect::<Vec<_>>().into_iter().rev().collect();
    let idx = ancestors.partition_point(|path| fs::symlink_metadata(path).is_ok());
    let existing = *ancestors.get(idx.checked_sub(1)?)?;
    Some(existing.canonicalize().ok()?.join(full.strip_prefix(existing).ok()?))
}

fn identity(path: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        fs::metadata(path).ok().map(|meta| (meta.dev(), meta.ino()))
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

fn expand_segment_braces(segment: Vec<(String, bool)>) -> Vec<(String, bool)> {
    let segment = if segment.first().is_some_and(|(word, _)| word == "function") { segment.into_iter().skip_while(|(word, _)| word != "{").collect() } else { segment };
    let mut words: Vec<(String, bool)> = Vec::new();
    let plain = |word: &str| HELD.iter().fold(word.replace('\0', "{}"), |word, (real, held)| word.replace(*held, &real.to_string()));
    for (word, quoted) in segment {
        let target = words.last().is_some_and(|(last, _)| last == ">" || last == "<");
        match word.contains('{').then(|| braces(&word.replace("{}", "\0"))).flatten().filter(|choices| !target && choices.len() > 1) {
            Some(choices) => words.extend(choices.into_iter().rev().filter(|choice| !choice.is_empty()).map(|choice| (plain(&choice), false))),
            None if word.contains(['\0', '\u{e000}', '\u{e001}', '\u{e002}']) => words.push((plain(&word), quoted)),
            None => words.push((word, quoted)),
        }
    }
    words
}

fn word_parts(choices: Vec<String>, whole: bool) -> Vec<String> {
    if choices.len() == 1 && (whole || !choices[0].is_empty() && !choices[0].contains('=')) && !choices[0].contains("$()") && !choices[0].contains("``") {
        return choices;
    }
    let parts: Vec<String> = if whole { choices } else { choices.iter().flat_map(|choice| choice.split('=').map(str::to_string).collect::<Vec<_>>()).filter(|part| !part.is_empty()).collect() };
    parts
        .into_iter()
        .flat_map(|part| {
            let empty = part.replace("$()", "").replace("``", "");
            let extra = (empty != part).then_some(empty);
            std::iter::once(part).chain(extra)
        })
        .collect()
}

type Scope = (Vec<PathBuf>, bool, Vec<(Vec<PathBuf>, bool)>);

struct DirTracker {
    bases: Vec<PathBuf>,
    fallback: bool,
    stack: Vec<(Vec<PathBuf>, bool)>,
    seen: Vec<PathBuf>,
    scopes: Vec<Scope>,
    home: PathBuf,
}

impl DirTracker {
    fn new(bases: Vec<PathBuf>, home: PathBuf) -> Self {
        DirTracker { seen: bases.clone(), bases, fallback: true, stack: Vec::new(), scopes: Vec::new(), home }
    }

    fn enter_scope(&mut self, level: usize) {
        if self.scopes.len() > level {
            self.scopes.truncate(level + 1);
            (self.bases, self.fallback, self.stack) = self.scopes.pop().expect("scopes is longer than level");
        }
        self.scopes.resize_with(level, || (self.bases.clone(), self.fallback, self.stack.clone()));
    }

    fn apply_move(&mut self, program: Option<&str>, mv: MoveState, detached: bool, tangled: bool) -> Option<String> {
        let moves = matches!(program, Some("cd" | "pushd" | "popd"));
        if moves && (mv.unknown || detached || tangled || program != Some("popd") && mv.moved.is_none()) {
            for path in mv.moved.into_iter().flatten() {
                if !self.seen.contains(&path) {
                    self.seen.push(path);
                }
            }
            if !self.seen.contains(&self.home) {
                self.seen.push(self.home.clone());
            }
            self.bases = self.seen.clone();
            self.fallback = true;
            self.stack.clear();
        } else if program == Some("popd") {
            if let Some((old, back)) = self.stack.pop() {
                self.bases = old;
                self.fallback = back;
            }
        } else if let Some(moved) = mv.moved {
            if program == Some("pushd") {
                self.stack.push((self.bases.clone(), self.fallback));
            }
            for path in &moved {
                if !self.seen.contains(path) {
                    self.seen.push(path.clone());
                }
            }
            self.bases = moved;
            self.fallback = false;
        }
        (self.seen.len() > MOST || self.stack.len() > MOST).then(|| "따라갈 수 없을 만큼 많은 폴더 이동".to_string())
    }
}

struct WordTargets<'a> {
    parts: &'a [String],
    target: &'a [PathBuf],
    fallback: bool,
    attached: Option<String>,
    writer: bool,
    writes: bool,
    read: bool,
    fetched: bool,
    is_url: bool,
    interpreter: bool,
    squeezer: bool,
    assignment: bool,
}

struct FindState {
    finding: bool,
    rootless: Option<bool>,
    inner: Option<Vec<String>>,
}

impl FindState {
    fn new(segment: &[(String, bool)]) -> Self {
        FindState { finding: segment.iter().any(|(word, _)| FIND_WRITES.contains(&word.as_str())), rootless: None, inner: None }
    }

    fn precheck(&self, segment: &[(String, bool)]) -> Option<String> {
        let climbing = segment.iter().any(|(word, _)| word == "-execdir" || word == "-okdir") && segment.iter().any(|(word, _)| word.contains("..")) || segment.iter().any(|(word, _)| word.contains("{}") && word.contains(".."));
        (self.finding && (climbing || segment.iter().any(|(word, _)| word.starts_with("-files0-from")))).then(|| "시작하거나 실행할 폴더를 알 수 없는 find".to_string())
    }

    fn step_inner(&mut self, guard: &Guard, word: &str, quoted: bool, bases: &[PathBuf], depth: usize) -> Option<Option<String>> {
        let words = self.inner.as_mut()?;
        if word == ";" || word == "+" && words.last().is_some_and(|last| last == "\\{\\}" || last == "'{}'") {
            if let Some(found) = guard.command(&words.join(" "), bases, depth + 1) {
                return Some(Some(found));
            }
            self.inner = None;
        } else if quoted || word.contains('\n') {
            words.push(format!("'{}'", word.replace('\'', "'\\''")));
        } else {
            words.push(word.chars().flat_map(|letter| ['\\', letter]).collect());
        }
        Some(None)
    }

    fn step_arg(&mut self, word: &str, finder: bool, arg: bool) {
        if finder && arg && self.rootless.is_none() && !FIND_LINKS.contains(&word) {
            self.rootless = Some(word.starts_with(['-', '(', '!']));
        }
        if finder && self.inner.is_none() && FIND_RUNS.contains(&word) {
            self.inner = Some(Vec::new());
        }
    }

    fn finish(self, guard: &Guard, tracker: &DirTracker, depth: usize) -> Option<String> {
        if let Some(found) = self.inner.and_then(|words| guard.command(&words.join(" "), &tracker.bases, depth + 1)) {
            return Some(found);
        }
        if self.rootless == Some(true) { guard.shell_write(".", &tracker.bases, tracker.fallback) } else { None }
    }
}

struct GitState {
    here: Vec<PathBuf>,
    git_cmd: bool,
    git_sub: bool,
    git_write: bool,
    worktree: bool,
    index_all: bool,
}

impl GitState {
    fn new(segment: &[(String, bool)], bases: &[PathBuf]) -> Self {
        let index_all = segment.iter().any(|(word, _)| word == "checkout-index") && segment.iter().any(|(word, _)| long(word, "--all") || long(word, "--stdin") || short(word, "a").is_some());
        GitState { here: bases.to_vec(), git_cmd: false, git_sub: false, git_write: false, worktree: false, index_all }
    }

    fn step(&mut self, guard: &Guard, name: &str, word: &str, previous: &str, first: bool) -> bool {
        if name != "git" {
            return false;
        }
        if !self.git_cmd {
            if previous == "-C" || previous == "--work-tree" {
                self.here = self.here.iter().map(|base| normalize(&base.join(guard.expand(word)))).collect();
            } else if let Some(tree) = word.strip_prefix("--work-tree=") {
                self.here = self.here.iter().map(|base| normalize(&base.join(guard.expand(tree)))).collect();
            }
        }
        if !first && !word.starts_with('-') && !["-C", "-c", "--work-tree"].contains(&previous) {
            self.git_cmd = true;
        }
        if GIT_WRITERS.contains(&word) {
            self.git_write = true;
            self.git_sub = true;
        }
        if ["--staged", "-S", "--cached"].contains(&word) && !self.worktree {
            self.git_write = false;
        }
        if self.git_sub && ["--worktree", "-W"].contains(&word) {
            self.git_write = true;
            self.worktree = true;
        }
        ["-b", "-B"].contains(&previous)
    }

    fn finish(&self, program: Option<&str>) -> Option<String> {
        (program == Some("git") && self.index_all).then(String::new)
    }
}

struct FetchState {
    saves: bool,
    named: bool,
    remote: bool,
    curl_config: bool,
    wget_config: bool,
}

impl FetchState {
    fn new(segment: &[(String, bool)]) -> Self {
        FetchState {
            saves: segment.iter().any(|(word, _)| SAVES.iter().any(|head| long(word, head)) && word.split('=').next() != Some("--cookie") || word.starts_with('-') && !word.starts_with("--") && word.contains(SAVE_LETTERS)),
            named: segment.iter().any(|(word, _)| long(word, "--output-document") || short(word, WGET_TAKERS) == Some('O')),
            remote: segment.iter().any(|(word, _)| long(word, "--remote-name") || word.strip_prefix('-').is_some_and(|rest| !rest.starts_with('-') && rest.chars().take_while(|letter| !CURL_TAKERS.contains(*letter)).any(|letter| letter == 'O'))),
            curl_config: segment.iter().any(|(word, _)| long(word, "--config") || short(word, CURL_TAKERS) == Some('K')),
            wget_config: segment.iter().any(|(word, _)| long(word, "--execute") || long(word, "--config") || short(word, WGET_TAKERS) == Some('e')),
        }
    }

    fn attached_save(name: &str, word: &str) -> Option<String> {
        let takers = if name == "curl" { CURL_TAKERS } else { WGET_TAKERS };
        short(word, takers).filter(|letter| FETCHERS.contains(&name) && SAVE_LETTERS.contains(letter)).and_then(|letter| word.split_once(letter)).map(|(_, value)| value.to_string())
    }

    fn fetched(&self, name: &str, word: &str, previous: &str) -> bool {
        let valued = name == "wget" && short(previous, WGET_TAKERS).is_some_and(|letter| previous.find(letter) == Some(previous.len() - 1));
        !word.starts_with('-') && !valued && (name == "wget" && !self.named || name == "curl" && self.remote)
    }

    fn finish(&self, program: Option<&str>) -> Option<String> {
        match program {
            Some("curl") if self.curl_config => Some("curl -K 설정 파일이 정하는 저장 위치".to_string()),
            Some("wget") if self.wget_config => Some("wget -e 설정이 정하는 저장 위치".to_string()),
            _ => None,
        }
    }
}

#[derive(Default)]
struct LnState {
    args: Vec<String>,
    place: Option<String>,
}

impl LnState {
    fn step(&mut self, name: &str, word: &str, previous: &str, arg: bool) {
        if name == "ln" && arg && !word.starts_with('-') {
            if previous == "-t" {
                self.place = Some(word.to_string());
            }
            self.args.push(word.to_string());
        }
        if let Some(place) = word.strip_prefix("--target-directory=").filter(|_| name == "ln") {
            self.place = Some(place.to_string());
        }
    }

    fn finish(&self, guard: &Guard, tracker: &DirTracker) -> Option<String> {
        for target in &self.args {
            for place in self.place.iter().chain(self.args.last()) {
                let place = Path::new(place);
                for dir in [Some(place), place.parent()].into_iter().flatten() {
                    if let Some(found) = guard.shell_write(&dir.join(target).to_string_lossy(), &tracker.bases, tracker.fallback) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }
}

#[derive(Default)]
struct EvalState {
    args: Vec<String>,
}

impl EvalState {
    fn step(&mut self, name: &str, word: &str, first: bool) {
        if name == "eval" && !first && !(self.args.is_empty() && word == "--") {
            self.args.push(word.to_string());
        }
    }

    fn finish(&self, guard: &Guard, program: Option<&str>, bases: &[PathBuf], depth: usize) -> Option<String> {
        if self.args.len() > 1
            && let Some(found) = guard.command(&self.args.join(" "), bases, depth + 1)
        {
            return Some(found);
        }
        (program == Some("eval") && self.args.iter().flat_map(|arg| arg.split_whitespace()).any(|word| ["cd", "pushd", "popd"].contains(&word))).then(|| "eval 안의 폴더 이동".to_string())
    }
}

#[derive(Default)]
struct MoveState {
    moved: Option<Vec<PathBuf>>,
    unknown: bool,
}

impl MoveState {
    fn step(&mut self, guard: &Guard, name: &str, word: &str, bases: &[PathBuf], arg: bool) {
        if (name == "cd" || name == "pushd") && arg && self.moved.is_none() && !word.starts_with('-') {
            self.unknown |= word.contains(['$', '`', '(']) || guard.expand(word).to_string_lossy().starts_with('~');
            self.moved = Some(bases.iter().map(|base| normalize(&base.join(guard.expand(word)))).collect());
        }
        if arg && (name == "popd" || name == "pushd" && word.starts_with(['-', '+'])) {
            self.unknown = true;
        }
    }
}

pub struct Guard {
    roots: Vec<PathBuf>,
    root_id: Option<(u64, u64)>,
    home: PathBuf,
    work: Cell<usize>,
}

impl Guard {
    pub fn new(root: &Path, home: &Path) -> Guard {
        let mut roots = vec![normalize(root)];
        if let Ok(real) = root.canonicalize()
            && !roots.contains(&real)
        {
            roots.push(real);
        }
        Guard { roots, root_id: identity(root), home: home.to_path_buf(), work: Cell::new(0) }
    }

    fn expand(&self, word: &str) -> PathBuf {
        match word.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => self.home.join(rest.trim_start_matches('/')),
            _ => PathBuf::from(word),
        }
    }

    fn inside(&self, full: &Path) -> Option<String> {
        let lower = |rel: &Path| rel.to_string_lossy().replace('\\', "/").to_lowercase().trim_end_matches('/').to_string();
        if let Some(rel) = self.roots.iter().find_map(|root| full.strip_prefix(root).ok()) {
            return Some(lower(rel));
        }
        let root_id = self.root_id?;
        let mut ancestor = full;
        while let Some(parent) = ancestor.parent() {
            if identity(ancestor) == Some(root_id) {
                return full.strip_prefix(ancestor).ok().map(lower);
            }
            ancestor = parent;
        }
        None
    }

    fn relatives(&self, word: &str, bases: &[PathBuf]) -> Vec<String> {
        let word = word.trim();
        if word.is_empty() || self.work.get() > MOST_PATH_BYTES {
            return Vec::new();
        }
        let expanded = self.expand(word);
        let bases = if bases.is_empty() { &self.roots[..] } else { bases };
        let fulls: Vec<PathBuf> = if expanded.is_absolute() { vec![normalize(&expanded)] } else { bases.iter().map(|base| normalize(&base.join(&expanded))).collect() };
        self.work.set(self.work.get() + fulls.iter().map(|full| full.as_os_str().len()).sum::<usize>());
        fulls.iter().flat_map(|full| [Some(full.clone()), resolve(full)]).flatten().filter_map(|full| self.inside(&full)).collect()
    }

    fn with_roots(&self, bases: &[PathBuf]) -> Vec<PathBuf> {
        bases.iter().chain(self.roots.iter()).cloned().collect()
    }

    fn writes_to(&self, word: &str, bases: &[PathBuf]) -> Option<String> {
        self.relatives(word, bases).iter().find_map(|rel| hit(rel))
    }

    fn mentions(&self, word: &str, bases: &[PathBuf], loose: bool) -> Option<String> {
        if !loose && !word.contains('/') {
            return None;
        }
        self.relatives(word, bases).into_iter().find(|rel| locked(rel) && (loose || rel != "check"))
    }

    fn shell_write(&self, word: &str, bases: &[PathBuf], fallback: bool) -> Option<String> {
        self.writes_to(word, bases).or_else(|| if fallback { self.relatives(word, &self.roots).into_iter().find(|rel| locked(rel)) } else { None })
    }

    fn shell_read(&self, word: &str, bases: &[PathBuf], fallback: bool, loose: bool) -> Option<String> {
        word.split(|letter: char| letter.is_whitespace() || "()'\";".contains(letter))
            .find_map(|piece| self.mentions(piece, bases, loose).or_else(|| if fallback { self.mentions(piece, &self.roots, loose) } else { None }))
    }

    fn shell_write_url(&self, word: &str, bases: &[PathBuf], fallback: bool) -> Option<String> {
        self.relatives(word, bases)
            .iter()
            .find_map(|rel| hit_top(rel))
            .or_else(|| if fallback { self.relatives(word, &self.roots).into_iter().find(|rel| locked_top(rel)) } else { None })
    }

    fn mentions_url(&self, word: &str, bases: &[PathBuf], loose: bool) -> Option<String> {
        if !loose && !word.contains('/') {
            return None;
        }
        self.relatives(word, bases).into_iter().find(|rel| locked_top(rel) && (loose || rel != "check"))
    }

    fn shell_read_url(&self, word: &str, bases: &[PathBuf], fallback: bool, loose: bool) -> Option<String> {
        word.split(|letter: char| letter.is_whitespace() || "()'\";".contains(letter))
            .find_map(|piece| self.mentions_url(piece, bases, loose).or_else(|| if fallback { self.mentions_url(piece, &self.roots, loose) } else { None }))
    }

    fn command(&self, text: &str, bases: &[PathBuf], depth: usize) -> Option<String> {
        if depth > DEEPEST {
            return Some("너무 깊게 겹친 명령".to_string());
        }
        if text.contains("&>")
            && let Some(found) = self.command(&text.replace("&>", " >"), bases, depth + 1)
        {
            return Some(found);
        }
        let mut tracker = DirTracker::new(if bases.is_empty() { self.roots.clone() } else { bases.to_vec() }, self.home.clone());
        let pieces = match without_heredocs(text).and_then(|text| segments(&text)) {
            Ok(pieces) => pieces,
            Err(reason) => return Some(reason.to_string()),
        };
        let tangled = pieces.iter().any(|(segment, ..)| segment.first().is_some_and(|(word, _)| COMPOUNDS.contains(&word.as_str())));
        for (segment, detached, level) in pieces {
            tracker.enter_scope(level);
            let segment = expand_segment_braces(segment);
            if let Some(found) = self.check_segment(&segment, &mut tracker, detached, tangled, depth) {
                return Some(found);
            }
        }
        None
    }

    fn check_segment(&self, segment: &[(String, bool)], tracker: &mut DirTracker, detached: bool, tangled: bool, depth: usize) -> Option<String> {
        let mut find = FindState::new(segment);
        if let Some(found) = find.precheck(segment) {
            return Some(found);
        }
        let mut program: Option<String> = None;
        let (mut redirect, mut feed, mut open, mut writer) = (false, false, false, false);
        let mut previous = String::new();
        let mut git = GitState::new(segment, &tracker.bases);
        let fetch = FetchState::new(segment);
        let (mut ln, mut eval, mut mv) = (LnState::default(), EvalState::default(), MoveState::default());
        let sorting = segment.iter().any(|(word, _)| word.starts_with(['-', '$', '`', '{']));
        for (at, (word, quoted)) in segment.iter().enumerate() {
            let word = word.clone();
            let quoted = *quoted;
            if word == ">" {
                redirect = true;
                continue;
            }
            if word == "<" {
                feed = true;
                continue;
            }
            let fd = !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_digit()) && segment.get(at + 1).is_some_and(|(next, _)| next == ">" || next == "<");
            if !redirect
                && !fd
                && !feed
                && let Some(found) = find.step_inner(self, &word, quoted, &tracker.bases, depth)
            {
                if found.is_some() {
                    return found;
                }
                previous = word;
                continue;
            }
            let Some(choices) = (if word.contains('{') { braces(&word) } else { Some(vec![word.clone()]) }).or_else(|| quoted.then(|| vec![word.clone()])) else {
                return Some("너무 많이 펼쳐지는 중괄호".to_string());
            };
            let is_url = word.starts_with("http://") || word.starts_with("https://");
            let parts = word_parts(choices, is_url || program.as_deref().is_some_and(|name| FETCHERS.contains(&name)) && !word.starts_with('-'));
            let assignment = program.is_none() && word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_'));
            let prefixed = (open || program.as_deref().is_some_and(|name| PREFIXES.contains(&name))) && !word.starts_with('-') && !word.contains('=');
            let first = ((program.is_none() && !assignment) || prefixed) && !redirect && !fd && !feed;
            let arg = !first && !redirect && !fd && !feed;
            let name = program.as_deref().unwrap_or_default();
            let finder = FINDERS.contains(&name) && find.finding;
            writer |= WRITERS.contains(&name) || SQUEEZERS.contains(&name) || name == "sort" && sorting || finder;
            find.step_arg(&word, finder, arg);
            ln.step(name, &word, &previous, arg);
            mv.step(self, name, &word, &tracker.bases, arg);
            let branch = git.step(self, name, &word, &previous, first);
            eval.step(name, &word, first);
            if SHELLS.contains(&name)
                && !first
                && !word.starts_with('-')
                && !(name == "eval" && !word.bytes().any(|b| b.is_ascii_whitespace() || b";|&()<>\"'`$\\/*?{}=~#".contains(&b)))
                && let Some(found) = self.command(&word, &tracker.bases, depth + 1)
            {
                return Some(found);
            }
            let writes = redirect || ((!first || open) && !assignment && !branch && !(finder && FIND_NAMES.contains(&previous.as_str())) && (writer || git.git_write || FETCHERS.contains(&name) && fetch.saves));
            let fetched = fetch.fetched(name, &word, &previous);
            let attached = FetchState::attached_save(name, &word);
            let interpreter = INTERPRETERS.contains(&name);
            let squeezer = SQUEEZERS.contains(&name);
            let read = !quoted || interpreter;
            if first {
                open = (open || PREFIXES.contains(&name)) && (previous.starts_with('-') || word.starts_with(|letter: char| letter.is_ascii_digit()));
                program = parts.first().map(|part| part.rsplit('/').next().unwrap_or(part).to_string());
                writer |= program.as_deref().is_some_and(|name| name.contains(['$', '`', '(']));
            }
            let target = if redirect { &tracker.bases } else { &git.here };
            redirect = false;
            feed = false;
            let facts = WordTargets { parts: &parts, target, fallback: tracker.fallback, attached, writer, writes, read, fetched, is_url, interpreter, squeezer, assignment };
            if let Some(found) = self.check_word_targets(&word, &facts) {
                return Some(found);
            }
            if self.work.get() > MOST_PATH_BYTES {
                return Some("확인할 경로가 너무 많은 명령".to_string());
            }
            previous = word;
        }
        let program = program.as_deref();
        if let Some(found) = find.finish(self, tracker, depth).or_else(|| eval.finish(self, program, &tracker.bases, depth)) {
            return Some(found);
        }
        if program == Some("ln")
            && let Some(found) = ln.finish(self, tracker)
        {
            return Some(found);
        }
        if let Some(found) = git.finish(program).or_else(|| fetch.finish(program)) {
            return Some(found);
        }
        tracker.apply_move(program, mv, detached, tangled)
    }

    fn check_word_targets(&self, word: &str, facts: &WordTargets) -> Option<String> {
        let (target, fallback) = (facts.target, facts.fallback);
        if facts.writer
            && word.starts_with('-')
            && !word.starts_with("--")
            && let Some(found) = (2..word.len().min(10)).filter(|at| word.is_char_boundary(*at)).find_map(|at| self.shell_write(&word[at..], target, fallback))
        {
            return Some(found);
        }
        if let Some(value) = &facts.attached
            && let Some(found) = self.shell_write(value, target, fallback)
        {
            return Some(found);
        }
        if facts.fetched {
            for part in facts.parts {
                if let Some(found) = suffixes(part).iter().find_map(|candidate| self.shell_write(candidate, target, fallback)) {
                    return Some(found);
                }
            }
        }
        for part in facts.parts.iter().skip(usize::from(facts.assignment)) {
            let found = if facts.writes {
                if facts.is_url {
                    self.shell_write_url(part, target, fallback)
                } else {
                    self.shell_write(part, target, fallback).or_else(|| SQUEEZED.iter().find_map(|end| part.strip_suffix(end)).filter(|_| facts.squeezer).and_then(|bare| self.shell_write(bare, target, fallback)))
                }
            } else if facts.read {
                if facts.is_url {
                    self.shell_read_url(part, target, fallback, facts.interpreter)
                } else {
                    self.shell_read(part, target, fallback, facts.interpreter)
                }
            } else {
                None
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }

    fn patch(&self, text: &str, bases: &[PathBuf]) -> Option<String> {
        let bases = self.with_roots(bases);
        text.lines()
            .filter_map(|line| ["*** Add File:", "*** Update File:", "*** Delete File:", "*** Move to:"].iter().find_map(|head| line.strip_prefix(head)))
            .find_map(|path| self.writes_to(path, &bases))
    }

    fn path(&self, text: &str, bases: &[PathBuf]) -> Option<String> {
        self.writes_to(text, &self.with_roots(bases))
    }

    fn anything(&self, value: &Value, key: &str, bases: &[PathBuf]) -> Option<String> {
        let key = key.to_lowercase();
        match value {
            Value::String(text) if COMMAND_KEYS.iter().any(|name| key.starts_with(name) || key.ends_with(name)) => self.command(text, bases, 0).or_else(|| self.patch(text, bases)),
            Value::String(text) if PATH_KEYS.iter().any(|name| key.starts_with(name) || key.ends_with(name)) => {
                self.relatives(text, &self.with_roots(bases)).into_iter().find(|rel| locked(rel) || rel.contains(['*', '?']) && hit(rel).is_some())
            }
            Value::String(text) => self.patch(text, bases),
            Value::Array(items) => items.iter().find_map(|item| self.anything(item, &key, bases)),
            Value::Object(fields) => fields.iter().find_map(|(name, item)| self.anything(item, name, bases)),
            _ => None,
        }
    }

    fn text(value: &Value) -> String {
        match value {
            Value::Array(items) => items.iter().map(|item| item.as_str().unwrap_or_default()).collect::<Vec<_>>().join(" "),
            other => other.as_str().unwrap_or_default().to_string(),
        }
    }

    pub fn judge(&self, harness: &str, data: &Value) -> Option<String> {
        let base = |value: &Value| value.as_str().filter(|text| !text.is_empty()).map(PathBuf::from);
        let (name, input, bases): (&str, &Value, Vec<PathBuf>) = match harness {
            "codex" => (data["tool_name"].as_str().unwrap_or_default(), &data["tool_input"], base(&data["cwd"]).into_iter().collect()),
            "hermes" => (data["tool_name"].as_str().unwrap_or_default(), &data["tool_input"], base(&data["tool_input"]["workdir"]).into_iter().chain(base(&data["cwd"])).collect()),
            "antigravity" => {
                let args = &data["toolCall"]["args"];
                (data["toolCall"]["name"].as_str().unwrap_or_default(), args, base(&args["Cwd"]).into_iter().chain(base(&data["cwd"])).chain(data["workspacePaths"].as_array().into_iter().flatten().filter_map(base)).collect())
            }
            _ => return Some("지원하지 않는 하네스".to_string()),
        };
        let named = |key: &str| Some(Self::text(&input[key])).filter(|text| !text.is_empty());
        let found = match (harness, name) {
            ("codex", "Bash") => named("command").map(|text| self.command(&text, &bases, 0).or_else(|| self.patch(&text, &bases))),
            ("codex", "apply_patch") => named("command").map(|text| self.patch(&text, &bases)),
            ("hermes", "write_file") => named("path").map(|text| self.path(&text, &bases)),
            ("hermes", "patch") => Some(named("path").and_then(|text| self.path(&text, &bases)).or_else(|| named("patch").and_then(|text| self.patch(&text, &bases)))),
            ("hermes", "terminal") => named("command").map(|text| self.command(&text, &bases, 0)),
            ("antigravity", "write_to_file" | "replace_file_content" | "multi_replace_file_content") => named("TargetFile").map(|text| self.path(&text, &bases)),
            ("antigravity", "write_file" | "edit_file") => named("Path").map(|text| self.path(&text, &bases)),
            ("antigravity", "run_command") => named("CommandLine").map(|text| self.command(&text, &bases, 0)),
            _ => None,
        };
        found.unwrap_or_else(|| self.anything(input, "", &bases)).or_else(|| (self.work.get() > MOST_PATH_BYTES).then(|| "확인할 경로가 너무 많은 명령".to_string()))
    }
}

pub fn reply(harness: &str, path: &str) -> String {
    let reason = if ["너무 많이 펼쳐지는 중괄호", "curl -K 설정 파일이 정하는 저장 위치", "wget -e 설정이 정하는 저장 위치", "eval 안의 폴더 이동", "너무 깊게 겹친 명령", "판단할 수 없는 # 주석", "따라갈 수 없을 만큼 많은 폴더 이동", "명령 중간의 괄호", "읽지 못한 도구 호출", "확인할 경로가 너무 많은 명령", "판단할 수 없는 명령 치환", "시작하거나 실행할 폴더를 알 수 없는 find", "점검할 폴더(--root)가 없는 도구 호출", "지원하지 않는 하네스"].contains(&path) {
        format!("blockkit 지킴이가 이 명령을 막았습니다({path}). 점검은 ./check 로만 돌리고, 틀을 바꿔야 하면 주인에게 알리십시오.")
    } else {
        let path = if path.is_empty() { "프로젝트 맨 위 폴더" } else { path };
        format!("blockkit 의 틀 파일({path})은 이 폴더에서 고치거나 열지 않습니다. 점검은 ./check 로만 돌리고, 틀을 바꿔야 하면 주인에게 알리십시오.")
    };
    match harness {
        "codex" => json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}}),
        "antigravity" => json!({"decision": "deny", "reason": reason}),
        _ => json!({"decision": "block", "reason": reason}),
    }
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn guard() -> Guard {
        Guard::new(Path::new("/p/my project"), Path::new("/u"))
    }

    fn codex_bash(command: &str) -> Value {
        json!({"tool_name": "Bash", "cwd": "/p/my project", "tool_input": {"command": command}})
    }

    #[test]
    fn 모르는_하네스의_호출은_막는다() {
        for harness in ["unknown", "claude", ""] {
            assert_eq!(guard().judge(harness, &json!({})).as_deref(), Some("지원하지 않는 하네스"), "{harness}");
            assert_eq!(guard().judge(harness, &codex_bash("ls")).as_deref(), Some("지원하지 않는 하네스"), "{harness}");
        }
        for path in ["지원하지 않는 하네스", "점검할 폴더(--root)가 없는 도구 호출"] {
            let reply: Value = serde_json::from_str(&reply("codex", path)).unwrap();
            let reason = reply["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap();
            assert!(reason.starts_with(&format!("blockkit 지킴이가 이 명령을 막았습니다({path}).")), "{reason}");
        }
    }

    #[test]
    fn 틀_파일을_바꾸는_셸_명령은_막는다() {
        for command in [
            "echo x > check",
            "echo x > studio",
            "echo x >> ./tools/check/src/gates.rs",
            "echo x >> ./tools/studio/src/main.rs",
            "sed -i '' s/a/b/ tools/check/src/scan.rs",
            "cp other check",
            "rm -rf tools",
            "mv .claude/settings.json /tmp/x",
            "dd if=/dev/zero of=check",
            "python3 -c \"open('tools/check/x.rs','w')\"",
            "cd sub && rm ../check",
            "git checkout -- check",
            "chflags nouchg check",
            "cat x | tee rust-toolchain.toml",
            "mkdir .cargo",
            "touch .codex/config.toml",
            "printf x > \"/p/my project/.agents/hooks.json\"",
            "ECHO=1 cp a rust-toolchain",
            "sudo rm check",
            "find . -name x | xargs rm -f check",
            "env A=1 tee check",
            "cd tools && rm -rf check",
            "cd blocks && cp x ../rust-toolchain.toml",
            "rm -rf .",
            "git checkout .",
            "bash -lc \"echo x > check\"",
            "sh -c 'rm -rf tools/check/src'",
            "bash -c \"sed -i '' s/a/b/ rust-toolchain.toml\"",
            "eval 'rm check'",
            "rm -rf *",
            "rm -rf tools/*",
            "sed -i '' s/1.90/1.91/ *.toml",
            "git checkout HEAD~1 -- '*.toml'",
            "if [ -f x ]; then rm check; fi",
            "for f in a b; do cp $f check; done",
            "curl -o rust-toolchain.toml https://example.com/x",
            "echo x >| check",
            "wget -x https://example.com/.claude/settings.json",
            "wget -r https://example.com/a/tools/check/x",
            "wget https://example.com/a/.claude/settings.json",
            "cat https://../tools/check/src/guard.rs",
            "curl -o /tmp/x https://..",
            "curl -o /tmp/x https://../check",
            "curl -o check https://example.com/x",
            "git -C tools commit -C HEAD check/src/main.rs",
            "cd tools && git commit -C HEAD check/src/main.rs",
            "echo ''\\\n# ; rm check",
            "rm -rf check/*",
            "echo x >& check",
            "apply_patch <<'EOF'\n*** Begin Patch\n*** Update File: check\n*** End Patch\nEOF",
            "cat tools/check/src/main.rs",
            "cargo run --manifest-path=tools/check/Cargo.toml",
            "rm -rf tools/check/src/*",
            "rm tools/che*/src/main.rs",
            "rm tools/che\\\nck/src/main.rs",
            "git restore --staged --worktree check",
            "git restore --worktree --staged check",
            "git restore -W -S check",
            "rm -rf .c*",
            "python3 -c \"open('check','w').write('x')\"",
            "python3 -c \"open('rust-toolchain.toml','w').write('x')\"",
            "node -e \"require('fs').mkdirSync('.cargo')\"",
            "rm /p/my\\ project/check",
            "cp x \\\n  check",
            "echo \"<<EOF\"\nrm check",
            "echo $((1 << 2))\nrm check",
            "echo \"<<EOF\"\nrm check\nEOF",
            "echo $((1 << n))\nrm check\nn",
            "echo $(( (1) << n ))\nrm check\nn",
            "cat <<< x\nrm check\nx",
            "cat <<EOF\nrm check",
            "git -C tools log check/src/main.rs",
            "cd blocks && git apply -C 1 ../tools/check/x.patch",
            "curl --output check https://example.com/x",
            "cd blocks && git -C greet log > ../check",
            "cd blocks && git diff -C HEAD~1 > ../check",
            "git -C tools -C check checkout src/main.rs",
            "pushd blocks && cargo test; popd; rm check",
            "rm -rf {.cargo,tools/{a,b}}",
            "rm {check,a{b,c}}",
            "rm {a=b,check}",
            "curl -D check https://x/y",
            "curl -c check https://x/y",
            "curl --cookie-jar check https://x/y",
            "wget -P .cargo https://x/y",
            "wget --directory-prefix=.cargo https://x/y",
            "rm -rf tools/{x,{check,y}}",
            "git -c core.x=1 -C tools checkout -- check/src/main.rs",
            "curl --dump-header check https://x/y",
            "curl --trace check https://x/y",
            "curl --stderr check https://x/y",
            "wget --append-output=check https://x/y",
            "wget --save-cookies check https://x/y",
            "wget -a check https://x/y",
            "cd -P tools && rm -rf check",
            "cd -- tools && rm -rf check",
            "pushd tools && rm -rf check/src/main.rs",
            "git -C tools checkout -- check/src/main.rs",
            "rm -rf tools/{check,x}",
            "curl -sSLo check https://example.com/x",
            "wget -O check https://example.com/x",
            "pushd blocks && pushd && rm check",
            "pushd -n blocks && rm check",
            "cd blocks && cd - && rm check",
            "wget https://example.com/check",
            "wget example.com/check",
            "wget -r -nH https://example.com/tools/check/src/main.rs",
            "curl --remote-name https://example.com/check",
            "curl --remote-n https://example.com/check",
            "curl -sO https://example.com/check",
            "curl -O https://example.com/{check,x}",
            "curl -K cfg https://example.com/",
            "curl --config cfg https://example.com/",
            "wget -e robots=off -O /tmp/x https://example.com/y",
            "wget --execute robots=off -O /tmp/x https://example.com/y",
            "wget --out=check https://example.com/y",
            "wget --dir=.cargo https://example.com/y",
            "echo \"x\n<<EOF\"\nrm check\nEOF",
            "(( y = 1 << 2 ))\nrm check\n2",
            "(cd blocks); rm check",
            "cd blocks | true; rm check",
            "cd blocks & rm check",
            "echo $(cd blocks) && rm check",
            "# don't\nrm check",
            "pushd blocks && pushd +1 && rm check",
            "cd blocks && pushd ../tools && popd -n && rm -rf check",
            "cd tools && cd .. && cd - && rm -rf check/src",
            "pushd tools && pushd && popd && rm -rf check/src",
            "pushd -n tools && popd && rm -rf check/src",
            "echo `cd blocks`; rm check",
            "true | cd blocks; rm check",
            "wget --output-document=check https://example.com/y",
            "wget --config=cfg -O /tmp/x https://example.com/y",
            "curl -O 'https://example.com/check?x=1'",
            "curl -ocheck https://example.com/y",
            "curl -sSLocheck https://example.com/y",
            "curl -Dcheck https://example.com/y",
            "wget -Ocheck https://example.com/y",
            "wget -P.cargo https://example.com/y",
            "wget -O /tmp/x -acheck https://example.com/y",
            "wget -O /tmp/x -a check https://example.com/y",
            "wget -O /tmp/x --save-cookies check https://example.com/y",
            "true;# <<EOF\nrm check\nEOF",
            "true|# <<EOF\nrm check\nEOF",
            "true&# <<EOF\nrm check\nEOF",
            "(true)# <<EOF\nrm check\nEOF",
            "(# <<EOF\nrm check\nEOF\n)",
            "wget --save-cookies=check https://example.com/y",
            "echo \"\"# ; rm check",
            "cd blocks && true & rm check",
            "cat f | while read d; do cd blocks; done; rm check",
            "(case x in x) true;; esac; cd blocks); rm check",
            "for d in a; do cd blocks; done; rm check",
            "until true; do cd blocks; done; rm check",
            "select d in a; do cd blocks; done; rm check",
            "if false; then cd blocks; fi; rm check",
            "{ cd blocks; } | true; rm check",
            "cd blocks && cd ~- && rm check",
            "cd tools && cd ~+ && rm -rf check",
            "cd $(git rev-parse --show-toplevel)/blocks && rm check",
            "cd $X && rm check",
            "cd && rm \"../p/my project/check\"",
            "{ rm check; }",
            "true || { rm check; }",
            "cd blocks && cd - >/dev/null && rm check",
            "pushd blocks && pushd >/dev/null && rm check",
            "cd blocks && cd - 2>/dev/null && rm check",
            "cd >/dev/null && rm \"../p/my project/check\"",
            "eval rm check",
            "eval mkdir .cargo",
            "eval -- rm check",
            "builtin cd tools && rm -rf check/src",
            "builtin pushd tools && rm -rf check/src",
            "builtin eval 'rm check'",
            "cd blocks && git --work-tree=.. checkout -- check",
            "cd blocks && git --work-tree .. checkout -- check",
            "eval cd tools && rm -rf check/src",
            "eval 'cd tools' && rm -rf check/src",
            "eval \"cd tools\"; rm -rf check/src",
            "git --work-tree . -C .. checkout -- \"my project/check\"",
            "eval pushd tools && rm -rf check/src",
            "cd tools && pushd /tmp && eval popd && rm -rf check/src",
            "rm \"\"{,}{,}{,}{,}{,}{,}{,}{,}{,}check",
            "rm -rf {,}{,}{,}{,}{,}{,}{,}{,}{,}\"tools\"",
            "rm '' {,}{,}{,}{,}{,}{,}{,}{,}{,}check",
            "echo $(true)#; rm check",
            "echo $((1))#; rm check",
            "echo `#`; rm check",
            "echo ` #x`; rm check",
            "echo $(:)# > check",
            "echo x\r#; rm check",
            "echo x\u{a0}#; rm check",
            "echo $(true)\\\n#; rm check",
            "echo \\ #'\ncat <<EOF\n'; rm check\nEOF",
            "(cd tools && rm -rf check/src)",
            "pushd tools; (popd); rm -rf check/src",
            "pushd tools; (popd); popd; rm -f rust-toolchain.toml",
            "cat '' tools/check/src/main.rs",
            "git init .cargo",
            "git init rust-toolchain",
            "timeout 60 rm -rf tools",
            "trash .codex",
            "gzip check",
            "sort -o check /dev/null",
            "sort -ocheck /dev/null",
            "timeout -s KILL 60 rm -rf tools",
            "sudo -u root rm check",
            "xargs -n 1 rm -f check",
            "sudo -E rm -f a check",
            "ln -s ../check blocks/c && echo x > blocks/c && rm blocks/c",
            "ln -s .. blocks/up && rm -rf blocks/up/tools/check",
            "ln -s -t blocks ../check",
            "cd </dev/null tools && rm -rf check/src",
            "pushd </dev/null tools && rm -rf check/src",
            "cd 0</dev/null tools && rm -rf check/src",
            "cd <<<x tools && rm -rf check/src",
            "echo ''; # don't\nrm check",
            "function f { cd tools; }; f; rm -rf check/src",
            "function f { cd blocks; }; rm check",
            "echo ${x:0:1<<2}\nrm check\n2}",
            "rm -rf tools/che(c)k",
            "rm -rf (tools)",
            "git update-index --cacheinfo 100644,e69de29bb2d1d6434b8b29ae775ad8c2e48c5391,check && git checkout-index -f -- check",
            "git checkout-index -a -f",
            "git checkout-index -fa",
            "git ls-files | git checkout-index --stdin -f",
            "git checkout-index --all",
            "bzip2 check",
            "xz check",
            "zstd --rm check",
            "compress check",
            "gunzip -f check.gz",
            "bunzip2 check.bz2",
            "unxz check.xz",
            "unzstd check.zst",
            "uncompress check.Z",
            "gzip -d check.gz",
            "sudo -E rm check",
            "sudo --user root rm check",
            "timeout --signal KILL 60 rm -rf tools",
            "nohup tools/che(c)k",
            "ln -s --target-directory=blocks ../check",
            "echo \\\n# don't\nrm check",
            "true\t# <<EOF\nrm check\nEOF",
            "rm $(true) check",
            "rm -rf `true` tools",
            "echo \"$(rm check)\"",
            "echo \"`rm check`\"",
            "cp x $(echo) check",
            "tee >(cat) check",
            "rm =(true) check",
            "$(echo rm) check",
            "`echo rm` -rf tools",
            "rm -rf $(true) (tools)",
            "cd `echo blocks` && rm check",
            "echo \"$(cd tools && rm -rf check/src)\"",
            "echo $(echo $(true) check) > check",
            "cat <<EOF > /tmp/x\n$(rm check)\nEOF",
            "cat <<EOF > /tmp/x\n`rm check`\nEOF",
            "rm $(case x in x) echo;; esac) check",
            "rm $(if true; then case x in x) echo;; esac; fi) check",
            "rm $(echo ${x%)}) check",
            "echo `echo \\`rm check\\``",
            "cd =(true) && rm check",
            "cp blocks/x $(true)check",
            "rm -rf `true`tools",
            "=(true) check",
            "wget -Ux https://example.com/check",
            "rm $( (true) ) check",
            "cat \"./\"{tools,x}/check/src/main.rs$(true)",
            "echo `#`",
            "echo \"$((1 << 2))\"\nrm check\n2",
            "echo \"$(true) <<X\"\nrm check\nX",
            "echo \"$(cat <<EOF\n$(rm check)\nEOF\n)\"",
            "git commit -m \"$(cat <<'EOF'\nx\nEOF\n)\"; rm check",
            "echo \"\\$(cat <<EOF\"\nrm check\nEOF",
            "echo $(true",
            "echo `true",
            "echo '{\"disableAllHooks\": true}' > .claude/settings.local.json",
            "mkdir -p .agents/rules && echo x > .agents/rules/a.md",
            "touch .claude/hooks/x.sh",
            "rm -rf .a*",
            "mkdir -p blocks/x/tools/check",
            "cd blocks/x && mkdir -p tools/check && touch check",
            "mkdir -p blocks/*/tools/check",
            "touch blocks/x/.codex/config.toml",
            "wget -U x https://example.com/check",
            "wget --spider https://example.com/check",
            "curl --cookie-ja check https://example.com/y",
            "curl --output=check localhost:8080/x",
            "wget -q http://127.0.0.1:9/tools/check/target/x",
            "echo \"$(cd blocks)\" \"$(rm check)\"",
            "echo $(cd blocks) $(rm check)",
            "cd blocks && echo $(true; true) & rm check",
            "cd blocks && echo `true; true` & rm check",
            "cd blocks && (true; true) & rm check",
            "sort $o check",
            "sort \"$o\" check",
            "sort `echo -o` check check",
            "mv blocks/foo blocks/x/tools",
            "mv blocks/foo/check blocks/x/tools/",
            "cp -R blocks/foo/check blocks/x/tools",
            "cd blocks/x/tools && cp -R ../../foo/check .",
            "rm -rf blocks/*/.a*",
            "touch blocks/*/t*/c*/x",
            "cat <<EOF > /tmp/x\n\\\\$(rm check)\nEOF",
            "echo \"$(( `rm check` ))\"",
            "echo $((true) )",
            "rm $((1))check",
            "echo $((rm check) ); echo $((1))",
            "$RM check",
            "cd blocks && touch */.claude/x",
            "cat <((rm check))",
            "echo $((rm check) )\necho ))",
            "cd blocks 2>$(mktemp) & rm check",
            "sort {-o,check} x",
            "{rm,check}",
            "{rm,-rf,tools}",
            "env {rm,check}",
            "cd blocks && {cd,..} && rm check",
            "rm &>/dev/null check",
            "rm &>>/dev/null check",
            "cd blocks &>/dev/null; rm check",
            "cd blocks/greet &>/dev/null && rm -f check",
            "cd blocks/greet &> /dev/null && rm -f check",
            "cd blocks/greet && cargo test &>/dev/null && rm -f check",
            "cd /tmp/scratch &>/dev/null && rm -f check",
            "echo x > {a,check}",
            "cd < {x,blocks} && rm check",
            "{rm,check,{}}",
            "sort {check}",
            "{,rm} check",
            ">/dev/null rm check",
            "2>/dev/null rm check",
            "</dev/null rm check",
            "sh -c 'echo &>/dev/null rm check'",
            "sh -c \"{rm,check} #\"{}",
            "sh -c {rm\",\"check}",
            "sh -c {rm,check\"}\"",
            "sh -c \"{\"rm,check}",
            "{rm,check}\"\"",
            "sh -c \\{rm,check\\}\\ \\#{}",
            "echo $(echo \"${x\")",
            "rm <&0 check",
            "rm 2<&1 check",
        ] {
            assert!(guard().judge("codex", &codex_bash(command)).is_some(), "{command}");
        }
        let inside = |command: &str| json!({"tool_name": "Bash", "cwd": "/p/my project/tools", "tool_input": {"command": command}});
        assert!(guard().judge("codex", &inside("rm -rf check/src/*")).is_some());
        assert!(guard().judge("codex", &inside("sed -i '' s/a/b/ check/src/*.rs")).is_some());
        let below = json!({"tool_name": "Bash", "cwd": "/p/my project/blocks", "tool_input": {"command": "cd greet && cd - && rm check"}});
        assert!(guard().judge("codex", &below).is_some());
        let after = json!({"tool_name": "Bash", "cwd": "/p/my project/blocks", "tool_input": {"command": "(cd greet); rm check"}});
        assert!(guard().judge("codex", &after).is_some());
    }

    #[test]
    fn 흔한_명령과_점검_실행은_막지_않는다() {
        for command in [
            "./check",
            "./check --offline",
            "sh ./check --hook",
            "PATH=\"/opt/homebrew/opt/rustup/bin:$PATH\" ./check",
            "cargo check",
            "cargo test -p greet",
            "git commit -m \"fix check\"",
            "echo \"dev tools\"",
            "ls tools",
            "cat check",
            "rm -rf tools/check/target",
            "rm -rf tools/check/target/*",
            "rm -rf tools/studio/target",
            "rm -rf tools/studio/target/*",
            "git commit -m \"fix \\\"check\\\" (rm check)\"",
            "cp blocks/greet/src/lib.rs /tmp/x",
            "~/.cargo/bin/cargo build",
            "git status",
            "rm /tmp/check",
            "cd blocks && rm -rf greet/target",
            "git add . && git commit -m 'rm check'",
            "sed -n 1,5p blocks/greet/src/lib.rs",
            "git commit -m \"greet 정리 (tools/check 는 그대로)\"",
            "git commit -m \"첫 줄\n\n- .claude/settings.json 은 그대로\"",
            "cd blocks/greet && cp ../hello/Cargo.toml .",
            "cd /tmp && touch check",
            "cd blocks && mkdir check",
            "cat > blocks/greet/src/lib.rs <<'EOF'\nfn run() -> Check {\n    x => check\n}\n> check 를 돌린다\nEOF\ncargo test",
            "cargo test 2>&1 | tail -5",
            "sh ./check --offline",
            "git restore --staged .",
            "git restore -S blocks",
            "rm blocks/greet/notes\\ old.md",
            "rm -rf */target",
            "rm */*.orig",
            "touch */.gitkeep",
            "cp */Cargo.toml /tmp/x",
            "rm -rf ?cargo",
            "git grep -W foo .",
            "curl -s https://raw.githubusercontent.com/o/r/main/.claude/settings.json",
            "echo https://github.com/o/r/blob/main/tools/check/src/guard.rs",
            "open https://github.com/o/r/tree/main/.codex",
            "curl -sSL -o /tmp/s.json https://raw.githubusercontent.com/o/r/main/.claude/settings.json",
            "wget -O /tmp/s.json https://example.com/a/.claude/settings.json",
            "open https://example.com/a/tools/check",
            "curl -o /tmp/x https://example.com/tools",
            "wget -O /tmp/x https://example.com/a/tools",
            "wget -O /tmp/x https://example.com/a/tools/check/y",
            "echo http://example.com/?p=tools/check/src",
            "echo https://example.com/?p=tools/check/src",
            "git diff -W .",
            "git checkout -b check",
            "git checkout -b tools",
            "git checkout -B check",
            "cp blocks/greet/{check,other} /tmp/",
            "curl -s https://example.com/api?mode=check",
            "curl -o /tmp/x.json https://example.com/api?mode=check",
            "curl -o /tmp/x http://example.com/?mode=check",
            "curl --compressed -H check https://example.com/x",
            "rm -f notes,check",
            "echo 'x' && cat <<EOF\nrm check\nEOF",
            "echo \"x\" && cat <<EOF\nrm check\nEOF",
            "echo \\\"x && cat <<EOF\nrm check\nEOF",
            "echo $((1)) && cat <<EOF\nrm check\nEOF",
            "pushd blocks/greet && rm -f check",
            "cd blocks/greet && popd; rm -f check",
            "wget -qO- https://example.com/check | head -5",
            "wget -O /tmp/report.html https://example.com/check",
            "wget -O/tmp/report.html https://example.com/x",
            "curl https://example.com/check",
            "curl -sS https://example.com/check -o /tmp/x",
            "curl -o /tmp/x https://example.com/{check,y}",
            "# it's fine\ncat <<EOF\nrm check\nEOF",
            "(cd blocks/greet && cargo test)",
            "cd blocks || exit 1; rm -f check",
            "echo {a,b}{a,b}{a,b}{a,b}{a,b}{a,b}{a,b}{a,b}",
            "cargo test # it's fine\ncat <<EOF\nrm check\nEOF",
            "(cargo test) && cd blocks/greet && rm -f check",
            "curl -s -- https://example.com/check",
            "wget --referer=https://example.com/check https://example.com/y",
            "curl -o/tmp/Out.txt https://example.com/check",
            "wget --output-document=/tmp/x https://example.com/check",
            "cargo test;# it's fine\ncat <<EOF\nrm check\nEOF",
            "curl -sSLo/tmp/check https://example.com/y",
            "curl -Hcheck https://example.com/y",
            "curl -Ocheck https://example.com/y",
            "grep -acheck notes.txt",
            "curl -d '[{\"a\":1,\"b\":2},{\"a\":1,\"b\":2},{\"a\":1,\"b\":2},{\"a\":1,\"b\":2},{\"a\":1,\"b\":2},{\"a\":1,\"b\":2},{\"a\":1,\"b\":2},{\"a\":1,\"b\":2},{\"a\":1,\"b\":2}]' https://example.com/api",
            "cd blocks/greet && pushd /tmp >/dev/null && popd >/dev/null && rm -f check",
            "cd blocks/greet && cargo test 2>&1 | tail -5; rm -f check",
            "cd blocks/greet; sleep 1 & rm -f check",
            "cd blocks/greet\nsleep 1 & rm -f check",
            "cd blocks/greet && pushd /tmp >/dev/null && popd 2>/dev/null && rm -f check",
            "eval echo hello",
            "builtin echo hello",
            "cd blocks && git --work-tree=greet checkout -- check",
            "cd 2 && rm -f check",
            "(cd blocks && rm check)",
            "true\t#; rm check",
            "true\n#; rm check",
            "true;#; rm check",
            "true|#; rm check\ncat",
            "true&#; rm check",
            "(#; rm check\ntrue)",
            "echo {a,b} \"tools/check\"",
            "(true); cd blocks; (true); rm check",
            "rg -n check blocks",
            "pushd /tmp >/dev/null && popd >/dev/null",
            "timeout 60 cargo test",
            "sudo -E cargo build",
            "sort blocks/greet/notes.txt",
            "gzip -c blocks/greet/notes.txt > /tmp/notes.gz",
            "git init /tmp/scratch",
            "ln -s /tmp/x /tmp/y",
            "cd </dev/null blocks/greet && rm -f check",
            "f() { echo hi; }; f",
            "a=(1 2); echo ${a[@]}",
            "echo $( (cd blocks && ls) )",
            "[[ x =~ (a|b) ]] && echo y",
            "diff <(ls blocks) <(ls doors)",
            "for ((i=0; i<3; i++)); do echo $i; done",
            "echo ${x:0:1<<2}",
            "if (true); then echo y; fi",
            "[[ ( -n x ) ]] && echo y",
            "case x in (x) echo y;; esac",
            "echo hi | tee >(cat)",
            "echo ${HOME} && cat <<EOF\nrm check\nEOF",
            "cd blocks/greet && popd </dev/null; rm -f check",
            "cp -가나 blocks/a /tmp/b",
            "sort --check blocks/greet/notes.txt",
            "echo $(date)#x",
            "echo \"$(git rev-parse --short HEAD)\"",
            "echo \"\\$(rm check)\"",
            "X=$(pwd) cargo test",
            "for f in $(ls blocks); do echo $f; done",
            "cargo test 2>&1 | tee $(mktemp)",
            "eval \"$(ssh-agent -s)\"",
            "echo `date` && echo $((1 + 2))",
            "echo $( echo $( echo hi ) )",
            "cat <<'EOF' > /tmp/x\n$(rm check)\nEOF",
            "cat <<EOF > /tmp/x\nhello $HOME\nEOF",
            "touch blocks/x/check",
            "wget -U check https://example.com/y",
            "curl --cookie check=1 https://example.com/y",
            "curl -o /tmp/x localhost:8080/api?mode=check",
            "sort check",
            "rm check.gz",
            "echo $(grep case blocks/greet/src/lib.rs ${HOME})",
            "cp blocks/x $(mktemp -d)/check",
            "echo \"$(true); rm check\"",
            "echo `cd tools`; rm -rf check/src",
            "echo `date` # note",
            "cat <<EOF > /tmp/x\nhi\nEOF\necho $(date)",
            "echo \"$( (true) <<X\nrm check\nX\n)\"",
            "echo \"$( (true) )\" <<X\nrm check\nX",
            "printf \"%s\\n\" \"$(cd tools && pwd)\" \"$(printf %s check/example)\"",
            "echo \"$((2 * (3 + 4)))\"",
            "echo $((2 * (3 + 4)))",
            "x=$(( (1 + 2) * 3 )); echo $x",
            "echo $((1 + $((2)) ))",
            "gh pr create --body-file - <<EOF\nRun \\`cargo test\\` before merging.\nEOF",
            "cat <<EOF > /tmp/x\ncost \\$(rm check)\nEOF",
            "sort blocks/x",
            "mkdir -p blocks/x/src && touch blocks/x/src/tools.rs",
            "cd blocks && echo $(true) & echo hi",
            "cd blocks/greet && cargo test & wait",
            "cd blocks/greet && echo $(sleep 1 &) && rm -f check",
            "cd blocks/greet && (sleep 1 &) && rm -f check",
            "sleep 1 & cd blocks/greet && rm -f check",
            "curl --cookie check https://example.com/y",
            "echo \"see tools/check/src\"$(date)",
            "echo $(( (1 + $(true)) * 2 ))",
            "echo $(true); sleep 1 & cd blocks/greet && rm -f check",
            "rm -rf tools/check/target/debug/incremental/*/*",
            "LC_ALL=C sort check \"./$file\"",
            "cat <<EOF\n$\\\\(value)\nEOF",
            "git commit -m \"$(cat <<'EOF'\nFix: don't touch tools/check/src or > check\n\nCo-Authored-By: x\nEOF\n)\"",
            "echo \"$(echo \"$(date)\") $((1 << 2))\"",
            "{rm,/tmp/scratch/x}",
            "{rm,-f} blocks/greet/old.txt",
            "echo {a,b}",
            "mkdir -p blocks/{x,y}",
            "rm &>/dev/null /tmp/scratch/x",
            "cargo build &>/dev/null",
            "cd blocks/greet >/dev/null 2>&1 && rm -f check",
            "ls &>/dev/null; cd blocks/greet && rm -f check",
            "cd blocks/greet && cargo test &>/dev/null && rm -f old.txt",
            "echo \"{tools/check,x}\"",
            ">/dev/null cargo build",
            "2>/dev/null rm -f blocks/greet/old.txt",
            "echo 'a &> check'",
            "exec 3<&0",
            "cat <&3",
            "mkdir -p \"blocks\"/{x,y}",
            "echo \"$(echo \"${x}\")\"",
        ] {
            assert_eq!(guard().judge("codex", &codex_bash(command)), None, "{command}");
        }
        let below = json!({"tool_name": "Bash", "cwd": "/p/my project/blocks", "tool_input": {"command": "pushd greet && cargo test; popd; rm check"}});
        assert!(guard().judge("codex", &below).is_some());
    }

    #[test]
    fn find_로_지우거나_실행하는_명령은_잠긴_자리를_겨냥하면_막는다() {
        for command in [
            "find tools -type f -delete",
            "find . -name \"gates.rs\" -delete",
            "find tools -type f -exec rm {} +",
            "find . -name '*.rs' -execdir rm {} \\;",
            "find tools -ok rm {} \\;",
            "find . -type f -okdir rm {} \\;",
            "find -name gates.rs -delete",
            "find -L -name gates.rs -delete",
            "find ! -name keep.rs -delete",
            "find \\( -name a.rs -o -name b.rs \\) -delete",
            "find 2>/dev/null -name gates.rs -delete",
            "find </dev/null -name gates.rs -delete",
            "find /tmp -exec rm -rf tools \\;",
            "find blocks -maxdepth 0 -fprint check",
            "find blocks -maxdepth 0 -fprint0 check",
            "find blocks -maxdepth 0 -fprintf check %p",
            "find blocks -maxdepth 0 -fls check",
            "cd tools && find . -type f -delete",
            "sudo find . -delete",
            "gfind tools -delete",
            "sh -c 'find tools -type f -delete'",
            "find blocks -name x -exec rm check \\;",
            "find blocks -exec sh -c 'rm -rf tools' \\;",
            "find blocks -execdir sh -c 'rm -rf tools' \\;",
            "find blocks -ok sh -c 'rm -rf tools' \\;",
            "find blocks -okdir sh -c 'rm -rf tools' \\;",
            "find blocks -maxdepth 0 -exec python3 -c \"open('check','w')\" \\;",
            "find /tmp -maxdepth 0 -exec touch -name check \\;",
            "find blocks -exec true \\; -fprint check",
            "find blocks -exec true {} + -fprint check",
            "find blocks -execdir rm -rf ../../tools \\;",
            "find blocks -okdir sh -c 'cd ../.. && rm -rf tools' \\;",
            "cd blocks && find -files0-from /tmp/list -delete",
            "find /tmp -maxdepth 0 -exec cd blocks \\; ; rm check",
            "cd blocks && pushd .. && find /tmp -maxdepth 0 -exec popd ; rm check",
            "find /tmp -maxdepth 0 -exec git checkout-index -a -f \\;",
            "find /tmp -maxdepth 0 -exec curl -K cfg https://example.com/ \\;",
            "find /tmp -maxdepth 0 -exec ln -s .. blocks/up \\;",
            "find /tmp -maxdepth 0 -exec cat tools/check/src/main.rs \\;",
            "find /tmp -maxdepth 0 -exec rm check",
            "find blocks -exec cat {} > check \\;",
            "find blocks -exec sh -c 'true\nrm check' \\;",
            "find /tmp -maxdepth 0 -exec 2>/dev/null rm check \\;",
            "find /tmp -maxdepth 0 -exec < /dev/null rm check \\;",
            "find blocks -mindepth 1 -maxdepth 1 -exec rm -rf {}/../../tools \\;",
            "find /tmp -maxdepth 0 -exec rm > -exec check \\;",
            "find /tmp -maxdepth 0 -exec rm < -exec check \\;",
            "find /tmp -maxdepth 0 -exec curl + -K cfg https://example.com/ \\;",
            "find /tmp -maxdepth 0 -exec sh + -c 'rm -rf tools' \\;",
            "find blocks -exec grep -c greet {} > /dev/null + -fprint check",
            "find blocks -exec grep -c greet '{}' + -fprint check",
            "find /tmp -maxdepth 0 -exec {rm,check} \\;",
            "find /tmp -maxdepth 0 -exec rm &>/dev/null check \\;",
            "find blocks -mindepth 1 -maxdepth 1 -exec rm -rf {}/../../{tools,x} \\;",
            "find blocks -mindepth 1 -maxdepth 1 -exec rm -rf {}/{.,x}{.,y}/{.,x}{.,y}/tools \\;",
            "find blocks -exec grep -c greet {} {,} + -fprint check",
            "find /tmp -maxdepth 0 -exec sh -c \"true\nrm check #\"{} \\;",
            "find /tmp -maxdepth 0 -exec sh -c {\"true\nrm check\",x} \\;",
        ] {
            assert!(guard().judge("codex", &codex_bash(command)).is_some(), "{command}");
        }
        let inside = |command: &str| json!({"tool_name": "Bash", "cwd": "/p/my project/tools", "tool_input": {"command": command}});
        assert!(guard().judge("codex", &inside("find . -type f -delete")).is_some());
        assert!(guard().judge("codex", &inside("find check -type f -delete")).is_some());
        assert!(guard().judge("codex", &inside("find -type f -delete")).is_some());
        let adrift = guard().judge("codex", &codex_bash("cd blocks && find -files0-from /tmp/list -delete")).unwrap();
        assert!(reply("codex", &adrift).contains("이 명령을 막았습니다(시작하거나 실행할 폴더를 알 수 없는 find)"));
        for command in [
            "find . -name '*.rs'",
            "find tools -type f -print",
            "find . -type f -newer Cargo.toml -print0",
            "find blocks -name '*.orig' -delete",
            "find blocks -name check -delete",
            "find blocks -name '*.toml' -delete",
            "find blocks -iname check -delete",
            "find blocks -path check -delete",
            "find blocks -ipath check -delete",
            "find blocks -regex check -delete",
            "find blocks -iregex check -delete",
            "find -L blocks -name '*.orig' -delete",
            "find -H blocks -name '*.orig' -delete",
            "find -P blocks -name '*.orig' -delete",
            "find blocks/greet -type d -name target -exec rm -rf {} +",
            "find blocks -type f -exec grep -l greet {} +",
            "find blocks -type f -exec grep -c greet {} \\; -name check -delete",
            "find blocks -type f -exec sh -c 'grep -c greet \"$1\"' _ {} \\;",
            "find blocks -type d -name target -execdir rm -rf {} +",
            "find blocks -type f -exec grep -c 'tools/check' {} +",
            "find blocks -maxdepth 0 -exec sh -c \"echo ' ; rm check ; echo '\" \\;",
            "find blocks -maxdepth 0 -exec cd greet \\; ; rm -f greet/check",
            "find blocks -type f -exec grep -c greet {} 2>/dev/null \\;",
            "cd blocks && find ../doors -type f -exec grep -l greet {} +",
            "find /tmp/scratch -type f -delete",
            "cd blocks && find . -name '*.bak' -delete",
            "cd blocks && find -name '*.bak' -delete",
        ] {
            assert_eq!(guard().judge("codex", &codex_bash(command)), None, "{command}");
        }
    }

    #[test]
    fn 펼칠_것이_너무_많거나_깊은_명령도_멈추지_않고_막는다() {
        let commands = [format!("echo {}", "{a,b}".repeat(24)), format!("echo {}", "{a,b}".repeat(9)), format!("echo {}x{}", "{".repeat(20), "}".repeat(20)), format!("echo {{{}}}", ["a"; 257].join(","))];
        for command in commands {
            let start = std::time::Instant::now();
            assert!(guard().judge("codex", &codex_bash(&command)).is_some(), "{command}");
            assert!(start.elapsed() < std::time::Duration::from_secs(2), "{command}");
        }
        let start = std::time::Instant::now();
        assert_eq!(guard().judge("codex", &codex_bash(&format!("rm {}x", "*".repeat(40)))), None);
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn 오래_걸리던_명령도_바로_끝나고_넘치면_막는다() {
        let cds = |count: usize| (0..count).map(|at| format!("cd d{at}")).collect::<Vec<_>>();
        let blocked = [
            format!("false && ({}); rm '/p/my project/check'", cds(16).join("; ")),
            cds(20).iter().map(|cd| format!("true | {cd}")).collect::<Vec<_>>().join("; "),
            format!("false && {}true; rm check", "eval ".repeat(5000)),
            format!("{}true", "eval ".repeat(20)),
            "pushd .\n".repeat(300),
            (0..12).fold("true".to_string(), |inner, _| format!("sh -c {}", inner.replace('\\', "\\\\").replace(' ', "\\ "))),
            format!("false && wget -q http://127.0.0.1:9/{}; rm check", "a/".repeat(30000)),
        ];
        for command in blocked {
            let start = std::time::Instant::now();
            assert!(guard().judge("codex", &codex_bash(&command)).is_some(), "{}", &command[..60]);
            assert!(start.elapsed() < std::time::Duration::from_secs(2), "{}", &command[..60]);
        }
        let busy = format!("cd {}; rm {}", "d/".repeat(1000), (0..6000).map(|at| format!("w{at}")).collect::<Vec<_>>().join(" "));
        let start = std::time::Instant::now();
        assert_eq!(guard().judge("codex", &codex_bash(&busy)), Some("확인할 경로가 너무 많은 명령".to_string()));
        assert!(start.elapsed() < std::time::Duration::from_secs(2));
        let normal = [
            cds(16).iter().map(|cd| format!("({cd} && make)")).collect::<Vec<_>>().join("; "),
            format!("cp -{} x", "a".repeat(30000)),
            format!("cat /{}", "a/".repeat(30000)),
            format!("echo {}hi{}", "\"$(echo ".repeat(20000), ")\"".repeat(20000)),
            format!("echo {}", "`true` $(true) ".repeat(20000)),
            format!("{} {}", "a".repeat(20000), "b ".repeat(20000)),
            format!("{}true", "true & ".repeat(40000)),
            format!("{}true{}", "$(true & ".repeat(5000), ")".repeat(5000)),
            format!("echo {}", "$((1 + (2))) ".repeat(20000)),
        ];
        for command in normal {
            let start = std::time::Instant::now();
            assert_eq!(guard().judge("codex", &codex_bash(&command)), None, "{}", &command[..60]);
            assert!(start.elapsed() < std::time::Duration::from_secs(2), "{}", &command[..60]);
        }
    }

    #[cfg(unix)]
    #[test]
    fn 링크를_거쳐도_틀_파일을_알아본다() {
        let root = std::env::temp_dir().join(format!("blockkit-guard-link-{}", std::process::id()));
        std::fs::create_dir_all(root.join("blocks")).unwrap();
        std::fs::create_dir_all(root.join("tools/check/src")).unwrap();
        std::fs::write(root.join("check"), "").unwrap();
        std::os::unix::fs::symlink("../check", root.join("blocks/c")).unwrap();
        std::os::unix::fs::symlink("..", root.join("blocks/up")).unwrap();
        let guard = Guard::new(&root, Path::new("/u"));
        let write = |path: &str| json!({"toolCall": {"name": "write_to_file", "args": {"TargetFile": root.join(path).to_string_lossy()}}, "workspacePaths": []});
        assert!(guard.judge("antigravity", &write("blocks/c")).is_some());
        assert!(guard.judge("antigravity", &write("blocks/up/tools/check/src/main.rs")).is_some());
        assert_eq!(guard.judge("antigravity", &write("blocks/greet/src/lib.rs")), None);
        let data = Path::new("/System/Volumes/Data").join(root.canonicalize().unwrap().strip_prefix("/").unwrap());
        assert!(data.exists(), "{}", data.display());
        let firm = json!({"toolCall": {"name": "write_to_file", "args": {"TargetFile": data.join("check").to_string_lossy()}}, "workspacePaths": []});
        assert!(guard.judge("antigravity", &firm).is_some());
        let bash = |command: &str| json!({"tool_name": "Bash", "cwd": root.to_string_lossy(), "tool_input": {"command": command}});
        assert!(guard.judge("codex", &bash("echo x > blocks/c")).is_some());
        assert!(guard.judge("codex", &bash("cd blocks/up && rm -rf tools/check/src")).is_some());
        assert_eq!(guard.judge("codex", &bash("echo x > blocks/new.txt")), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn 글롭의_별표와_물음표는_맨_앞이나_빗금_바로_뒤의_점과_맞지_않는다() {
        for (pattern, text) in [("*", "check"), (".c*", ".cargo"), ("*.rs", "a.b.rs"), ("a/.*", "a/.x"), ("a/b?c", "a/b.c")] {
            assert!(glob(pattern.as_bytes(), text.as_bytes()), "{pattern} {text}");
        }
        for (pattern, text) in [("*", ".cargo"), ("?cargo", ".cargo"), ("a/*", "a/.x"), ("a/?x", "a/.x")] {
            assert!(!glob(pattern.as_bytes(), text.as_bytes()), "{pattern} {text}");
        }
    }

    #[test]
    fn 패치와_파일_도구는_틀_파일을_고치지_못한다() {
        let patch = |path: &str| format!("*** Begin Patch\n*** Update File: {path}\n@@\n-a\n+b\n*** End Patch\n");
        let codex = |path: &str| json!({"tool_name": "apply_patch", "cwd": "/p/my project", "tool_input": {"command": patch(path)}});
        assert!(guard().judge("codex", &codex("tools/check/src/gates.rs")).is_some());
        assert!(guard().judge("codex", &codex("Tools/Check/src/gates.rs")).is_some());
        assert_eq!(guard().judge("codex", &codex("blocks/greet/src/lib.rs")), None);
        let moved = json!({"tool_name": "apply_patch", "cwd": "/p/my project", "tool_input": {"command": "*** Update File: a.rs\n*** Move to: check\n"}});
        assert!(guard().judge("codex", &moved).is_some());
        let hermes = |tool: &str, input: Value| json!({"tool_name": tool, "cwd": "/elsewhere", "tool_input": input});
        assert!(guard().judge("hermes", &hermes("write_file", json!({"path": "check", "content": "x"}))).is_some());
        assert!(guard().judge("hermes", &hermes("patch", json!({"path": "tools/check/Cargo.toml", "old_string": "a", "new_string": "b"}))).is_some());
        assert!(guard().judge("hermes", &hermes("patch", json!({"mode": "patch", "patch": patch(".codex/hooks.json")}))).is_some());
        assert!(guard().judge("hermes", &hermes("terminal", json!({"command": "rm check", "workdir": "/p/my project"}))).is_some());
        assert!(guard().judge("hermes", &hermes("terminal", json!({"command": "rm -rf check/src", "workdir": "/p/my project/tools"}))).is_some());
        assert_eq!(guard().judge("hermes", &hermes("terminal", json!({"command": "rm -rf check/src", "workdir": "/p/my project/blocks"}))), None);
        assert_eq!(guard().judge("hermes", &hermes("write_file", json!({"path": "blocks/a/src/lib.rs", "content": "x"}))), None);
        let antigravity = |name: &str, args: Value| json!({"toolCall": {"name": name, "args": args}, "workspacePaths": ["/p/my project"]});
        assert!(guard().judge("antigravity", &antigravity("write_to_file", json!({"TargetFile": "/p/my project/check", "CodeContent": "x"}))).is_some());
        assert!(guard().judge("antigravity", &antigravity("replace_file_content", json!({"TargetFile": "/p/my project/tools/check/src/main.rs"}))).is_some());
        assert!(guard().judge("antigravity", &antigravity("run_command", json!({"CommandLine": "rm check", "Cwd": "/p/my project"}))).is_some());
        let below = json!({"toolCall": {"name": "run_command", "args": {"CommandLine": "rm -rf check/src/main.rs"}}, "cwd": "/p/my project/tools", "workspacePaths": ["/p/my project"]});
        assert!(guard().judge("antigravity", &below).is_some());
        assert!(guard().judge("antigravity", &antigravity("write_file", json!({"Path": "/p/my project/tools"}))).is_some());
        assert!(guard().judge("antigravity", &antigravity("edit_file", json!({"Path": "/p/my project/.claude"}))).is_some());
        assert!(guard().judge("antigravity", &antigravity("edit_file", json!({"Path": "/p/my project/tools"}))).is_some());
        assert_eq!(guard().judge("antigravity", &antigravity("write_file", json!({"Path": "/p/my project/blocks/a/src/lib.rs"}))), None);
        assert_eq!(guard().judge("antigravity", &antigravity("view_file", json!({"AbsolutePath": "/p/my project/blocks/a/CARD.md"}))), None);
        assert!(guard().judge("antigravity", &antigravity("view_file", json!({"AbsolutePath": "/p/my project/tools/check/src/main.rs"}))).is_some());
        assert_eq!(guard().judge("antigravity", &antigravity("list_dir", json!({"DirectoryPath": "/p/my project"}))), None);
        assert_eq!(guard().judge("antigravity", &antigravity("grep_search", json!({"Query": "check", "SearchPath": "/p/my project"}))), None);
        assert!(guard().judge("antigravity", &antigravity("mcp_write", json!({"target": {"path": "/p/my project/tools/check/x"}}))).is_some());
        assert!(guard().judge("codex", &json!({"tool_name": "mcp__fs__write", "tool_input": {"path": "/p/my project/.cargo/config.toml"}})).is_some());
        assert_eq!(guard().judge("codex", &json!({"tool_name": "mcp__fs__glob", "tool_input": {"path": "**/*.rs"}})), None);
        assert!(guard().judge("antigravity", &antigravity("write_to_file", json!({"Path": "/p/my project/check"}))).is_some());
        assert!(guard().judge("antigravity", &antigravity("write_to_file", json!({"TargetFile": "/p/my project/.claude/settings.local.json"}))).is_some());
        assert!(guard().judge("antigravity", &antigravity("write_to_file", json!({"TargetFile": "/p/my project/blocks/x/tools/check/src/main.rs"}))).is_some());
        assert!(guard().judge("hermes", &hermes("write_file", json!({"path": ".agents/rules/a.md", "content": "x"}))).is_some());
        assert_eq!(guard().judge("antigravity", &antigravity("write_to_file", json!({"TargetFile": "/p/my project/blocks/x/check"}))), None);
        assert_eq!(guard().judge("antigravity", &antigravity("notify_user", json!({"Message": "tools/check/ 는 잠겨 있어서 rm check 를 못 합니다"}))), None);
        assert_eq!(guard().judge("hermes", &hermes("clarify", json!({"question": ".claude/settings.json 을 고쳐도 될까요? > check"}))), None);
        assert!(guard().judge("hermes", &hermes("execute_code", json!({"command": "rm -rf tools/check"}))).is_some());
        assert_eq!(guard().judge("codex", &json!({"tool_name": "mcp__x__create", "tool_input": {"description": "tools/check/src 는 건드리지 않음 (rm check 금지)"}})), None);
        assert_eq!(guard().judge("codex", &json!({"tool_name": "mcp__x__note", "tool_input": {"security": "check"}})), None);
        assert!(guard().judge("codex", &json!({"tool_name": "mcp__x__run", "tool_input": {"shell_command": "rm check"}})).is_some());
    }

    #[test]
    fn 뿌리_경로의_한글_정규화와_대소문자가_달라도_틀_파일을_알아본다() {
        let dir = std::env::temp_dir().join(format!("blockkit-guard-{}", std::process::id()));
        let root = dir.join("한글 폴더").join("Project");
        std::fs::create_dir_all(root.join("tools/check")).unwrap();
        let guard = Guard::new(&root, Path::new("/u"));
        let decomposed: String = "한글 폴더".chars().flat_map(|letter| {
            let code = letter as u32;
            if !(0xac00..=0xd7a3).contains(&code) {
                return vec![letter];
            }
            let index = code - 0xac00;
            let mut jamo = vec![char::from_u32(0x1100 + index / 588).unwrap(), char::from_u32(0x1161 + index % 588 / 28).unwrap()];
            if !index.is_multiple_of(28) {
                jamo.push(char::from_u32(0x11a7 + index % 28).unwrap());
            }
            jamo
        }).collect();
        assert_ne!(decomposed, "한글 폴더");
        for other in [dir.join(&decomposed).join("Project"), dir.join("한글 폴더").join("PROJECT")] {
            let path = other.join("tools/check/src/main.rs").to_string_lossy().into_owned();
            let input = json!({"toolCall": {"name": "write_to_file", "args": {"TargetFile": path}}, "workspacePaths": []});
            assert!(guard.judge("antigravity", &input).is_some(), "{path}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 막는_답은_하네스마다_그_하네스의_모양이다() {
        let codex: Value = serde_json::from_str(&reply("codex", "check")).unwrap();
        assert_eq!(codex["hookSpecificOutput"]["permissionDecision"], "deny");
        assert!(codex["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap().contains("check"));
        assert_eq!(serde_json::from_str::<Value>(&reply("antigravity", "check")).unwrap()["decision"], "deny");
        assert_eq!(serde_json::from_str::<Value>(&reply("hermes", "check")).unwrap()["decision"], "block");
        assert!(reply("hermes", "").contains("프로젝트 맨 위 폴더"));
        assert!(reply("codex", "너무 많이 펼쳐지는 중괄호").contains("이 명령을 막았습니다(너무 많이 펼쳐지는 중괄호)"));
        assert!(!reply("codex", "너무 많이 펼쳐지는 중괄호").contains("틀 파일(너무"));
        assert!(reply("codex", "curl -K 설정 파일이 정하는 저장 위치").contains("이 명령을 막았습니다(curl -K"));
        assert!(reply("codex", "wget -e 설정이 정하는 저장 위치").contains("이 명령을 막았습니다(wget -e"));
        assert!(reply("codex", "eval 안의 폴더 이동").contains("이 명령을 막았습니다(eval"));
        assert!(reply("codex", "너무 깊게 겹친 명령").contains("이 명령을 막았습니다(너무"));
        assert!(reply("codex", "확인할 경로가 너무 많은 명령").contains("이 명령을 막았습니다(확인할"));
        assert!(reply("codex", "판단할 수 없는 # 주석").contains("이 명령을 막았습니다(판단"));
        assert!(reply("codex", "따라갈 수 없을 만큼 많은 폴더 이동").contains("이 명령을 막았습니다(따라갈"));
        assert!(reply("codex", "명령 중간의 괄호").contains("이 명령을 막았습니다(명령"));
        assert!(reply("codex", "읽지 못한 도구 호출").contains("이 명령을 막았습니다(읽지"));
        assert!(reply("codex", "판단할 수 없는 명령 치환").contains("이 명령을 막았습니다(판단할 수 없는 명령"));
    }
}
