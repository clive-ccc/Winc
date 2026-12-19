//! 生成 Doxygen 注释模板：读取光标处（或下方最近的）函数声明，抽出参数名与是否有返回值，
//! 在声明前插入带制表位的 `/** ... */` 注释骨架。
//!
//! 识别的是 C 系语言的常见函数声明写法：返回类型 + 函数名 + 参数表，再接 `{`、`;`、构造函数
//! 初始化列表、`const` / `noexcept` / `override` / `throws` 等修饰，支持跨多行的参数表。

use winc_i18n::t;

use super::*;

/// 支持生成 Doxygen 注释的语言标识。
const LANGUAGES: &[&str] = &[
    "c",
    "cpp",
    "csharp",
    "java",
    "javascript",
    "typescript",
    "php",
    "d",
    "objective-c",
];

/// 从函数声明中得到的注释要点。
#[derive(Debug, Default, PartialEq, Eq)]
struct Signature {
    /// 参数名，按声明顺序。
    params: Vec<String>,
    /// 是否生成 `@return`。
    returns: bool,
}

impl App {
    /// 在光标所在行（或下方最近的函数声明）前插入 Doxygen 注释模板。
    pub(in crate::app) fn insert_doxygen_comment(&mut self) {
        let plan = self.doxygen_comment_plan();
        match plan {
            DoxygenPlan::Insert { body, at } => {
                self.insert_code_snippet(&body, Some(at..at), Vec::new());
            }
            DoxygenPlan::Unsupported(language) => {
                self.flash(t!("editor-doxygen-unsupported", language = language));
            }
            DoxygenPlan::Unavailable => {}
        }
    }

    /// 计算要插入的模板和位置；不修改文档，便于先释放对文档的借用。
    fn doxygen_comment_plan(&self) -> DoxygenPlan {
        let Some(doc) = self.editor.active() else {
            return DoxygenPlan::Unavailable;
        };
        if doc.readonly_reason().is_some() || doc.terminal || doc.selections().0.len() != 1 {
            return DoxygenPlan::Unavailable;
        }
        let language = doc.highlighter.language();
        let block = language
            .block_comments
            .iter()
            .any(|(open, close)| *open == "/*" && *close == "*/");
        if !block || !LANGUAGES.contains(&language.id) {
            return DoxygenPlan::Unsupported(language.name);
        }
        let Some(rope) = doc.text().rope() else {
            // 大文件只在内存中保存改动，不在这里解析声明。
            return DoxygenPlan::Unavailable;
        };
        let cursor = doc.selection.head.min(rope.len_chars());
        let cursor_line = rope.char_to_line(cursor);
        let total_lines = rope.len_lines();
        let last_line = (cursor_line + 32).min(total_lines);
        let lines: Vec<String> = (cursor_line..last_line)
            .map(|i| {
                rope.line(i)
                    .to_string()
                    .trim_end_matches(['\r', '\n'])
                    .to_owned()
            })
            .collect();
        // 跳过光标下方的空行，从第一行有内容的文字开始找函数声明。
        let mut start = 0;
        while start < lines.len() && lines[start].trim().is_empty() {
            start += 1;
        }
        let (body, target) = if start < lines.len() {
            match parse_function(&lines[start..]) {
                Some(signature) => (comment_body(&signature), cursor_line + start),
                None => (generic_body(), cursor_line + start),
            }
        } else {
            (generic_body(), cursor_line)
        };
        let line = target.min(total_lines.saturating_sub(1));
        let line_start = rope.line_to_char(line);
        let line_text = rope.line(line).to_string();
        let indent_chars = line_text
            .chars()
            .take_while(|ch| *ch == ' ' || *ch == '\t')
            .count();
        DoxygenPlan::Insert {
            body,
            at: line_start + indent_chars,
        }
    }
}

/// 插入注释的计划。
enum DoxygenPlan {
    /// 在字符位置 `at` 插入片段正文 `body`。
    Insert {
        /// 片段正文，含制表位和末尾换行。
        body: String,
        /// 插入位置的字符偏移。
        at: usize,
    },
    /// 当前语言不支持 Doxygen 的块注释写法。
    Unsupported(&'static str),
    /// 没有可编辑的文档或内容不可用。
    Unavailable,
}

/// 有函数签名时生成的注释模板。
fn comment_body(signature: &Signature) -> String {
    let mut body = String::from("/**\n * @brief $1");
    let mut stop = 2;
    for param in &signature.params {
        body.push_str("\n * @param ");
        body.push_str(param);
        body.push_str(&format!(" ${stop}"));
        stop += 1;
    }
    if signature.returns {
        body.push_str(&format!("\n * @return ${stop}"));
    }
    body.push_str("\n */\n");
    body
}

/// 没有识别出函数签名时的通用模板。
fn generic_body() -> String {
    String::from("/**\n * @brief $1\n */\n")
}

/// 从 `lines`（第一行非空）开始拼出声明并解析；不是函数声明时返回 `None`。
fn parse_function(lines: &[String]) -> Option<Signature> {
    let mut decl = String::new();
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, line) in lines.iter().take(24).enumerate() {
        if index > 0 && line.trim().is_empty() && depth == 0 {
            break;
        }
        if !decl.is_empty() {
            decl.push('\n');
        }
        decl.push_str(line);
        let mut end = false;
        for ch in line.chars() {
            if let Some(mark) = quote {
                if escaped {
                    escaped = false;
                } else if ch == '\\' {
                    escaped = true;
                } else if ch == mark {
                    quote = None;
                }
                continue;
            }
            match ch {
                '"' | '\'' => quote = Some(ch),
                '(' => depth += 1,
                ')' => depth = (depth - 1).max(0),
                '{' | ';' if depth == 0 => {
                    end = true;
                    break;
                }
                _ => {}
            }
        }
        if end {
            break;
        }
    }
    if decl.trim().is_empty() {
        return None;
    }
    parse_declaration(&decl)
}

/// 解析一条声明文本。
fn parse_declaration(decl: &str) -> Option<Signature> {
    let chars: Vec<char> = decl.chars().collect();
    let mut from = 0;
    loop {
        let open = find_open(&chars, from)?;
        let mut end = open;
        while end > 0 && chars[end - 1].is_whitespace() {
            end -= 1;
        }
        let mut start = end;
        while start > 0 && is_ident_char(chars[start - 1]) {
            start -= 1;
        }
        if start == end {
            // `(` 前没有标识符：运算符重载、函数指针调用等，不当作函数声明。
            return None;
        }
        let name: String = chars[start..end].iter().collect();
        if is_control_keyword(&name) {
            return None;
        }
        if is_attribute_keyword(&name) {
            from = matching_close(&chars, open)? + 1;
            continue;
        }
        let close = matching_close(&chars, open)?;
        let prefix: String = chars[..start].iter().collect();
        let rest: String = chars[close + 1..].iter().collect();
        return build_signature(&name, &prefix, &rest, &chars[open + 1..close]);
    }
}

/// 由函数名、前面部分、`)` 之后的部分和参数表生成注释要点；不像函数声明时返回 `None`。
fn build_signature(name: &str, prefix: &str, rest: &str, params: &[char]) -> Option<Signature> {
    let rest = rest.trim();
    let rest_valid = rest.is_empty()
        || rest.starts_with('{')
        || rest.starts_with(';')
        || rest.starts_with(':')
        || rest.starts_with('=')
        || rest.starts_with('&')
        || rest.starts_with("->")
        || starts_with_keyword(rest, "const")
        || starts_with_keyword(rest, "volatile")
        || starts_with_keyword(rest, "noexcept")
        || starts_with_keyword(rest, "override")
        || starts_with_keyword(rest, "final")
        || starts_with_keyword(rest, "throw")
        || starts_with_keyword(rest, "throws")
        || starts_with_keyword(rest, "where")
        || starts_with_keyword(rest, "requires");
    if !rest_valid {
        return None;
    }
    // 析构函数 `~Foo()`：前缀末尾的 `~` 属于名字，不算返回类型。
    let mut prefix_owned = prefix.to_owned();
    let mut destructor = false;
    {
        let trimmed = prefix_owned.trim_end();
        if let Some(before) = trimmed.strip_suffix('~') {
            destructor = true;
            prefix_owned = before.to_owned();
        }
    }
    // 去掉模板声明 `template <...>` 和末尾的限定作用域 `Foo::`。
    let prefix_clean = clean_prefix(&prefix_owned);
    let prefix_clean = prefix_clean.trim();
    for bad in [
        '=', ';', ',', '.', '(', ')', '{', '}', '[', ']', '!', '?', '~', '^', '%', '|', '/', '+',
        '-', '"', '\'', '#', '$', '@',
    ] {
        if prefix_clean.contains(bad) {
            return None;
        }
    }
    let tokens = identifiers(prefix_clean);
    for token in &tokens {
        if is_invalid_prefix_word(token) {
            return None;
        }
    }
    let returns = if let Some(trailing) = rest.strip_prefix("->") {
        let result = trailing
            .split(['{', ';'])
            .next()
            .unwrap_or("")
            .trim();
        strip_qualifiers(result) != "void" && !result.is_empty()
    } else if destructor {
        false
    } else if prefix_clean.is_empty() {
        // 没有返回类型：只接受构造函数的定义，拒绝普通调用语句 `foo(x);`。
        if !(rest.starts_with(':') || rest.starts_with('{') || rest.starts_with('=')) {
            return None;
        }
        false
    } else {
        let remaining = strip_qualifiers(prefix_clean);
        if remaining.is_empty() {
            // 前缀只有限定符（如 `static inline`），也按构造函数处理。
            if !(rest.starts_with(':') || rest.starts_with('{') || rest.starts_with('=')) {
                return None;
            }
            false
        } else {
            !is_void_type(remaining)
        }
    };
    let mut param_names = Vec::new();
    let text: String = params.iter().collect();
    for part in split_top_level(&text, ',') {
        if let Some(param) = param_name(&part) {
            param_names.push(param);
        }
    }
    let _ = name;
    Some(Signature {
        params: param_names,
        returns,
    })
}

/// 去掉前缀开头的 `template <...>`、函数前的注解，以及末尾的 `Class::` 限定。
fn clean_prefix(prefix: &str) -> String {
    let mut text = prefix.trim().to_owned();
    loop {
        if let Some(rest) = strip_template_prefix(&text) {
            text = rest.trim_start().to_owned();
            continue;
        }
        if text.starts_with('@') {
            // Java 注解 `@Override`：去掉到空白为止的一项。
            let at = text.find(char::is_whitespace).unwrap_or(text.len());
            text = text[at..].trim_start().to_owned();
            continue;
        }
        break;
    }
    loop {
        let trimmed = text.trim_end();
        if !trimmed.ends_with("::") {
            break;
        }
        let before = trimmed[..trimmed.len() - 2].trim_end();
        let cut = before
            .rfind(|ch: char| !is_ident_char(ch))
            .map_or(0, |at| at + before[at..].chars().next().map_or(1, char::len_utf8));
        text = before[..cut].trim_end().to_owned();
    }
    text
}

/// 若 `text` 以 `template <...>` 开头，返回其后的部分。
fn strip_template_prefix(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let rest = text.strip_prefix("template")?;
    let after = rest.trim_start();
    if !after.starts_with('<') {
        return None;
    }
    let mut depth = 0i32;
    for (at, ch) in after.char_indices() {
        match ch {
            '<' => depth += 1,
            '>' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&after[at + 1..]);
                }
            }
            _ => {}
        }
    }
    None
}

/// 去掉返回类型前面的限定符词。
fn strip_qualifiers(text: &str) -> &str {
    let mut text = text.trim();
    const QUALIFIERS: &[&str] = &[
        "static",
        "inline",
        "virtual",
        "explicit",
        "extern",
        "friend",
        "public",
        "private",
        "protected",
        "async",
        "final",
        "abstract",
        "sealed",
        "unsafe",
        "register",
        "mutable",
        "const",
        "volatile",
        "constexpr",
        "consteval",
        "constinit",
        "__inline",
        "__forceinline",
    ];
    'outer: loop {
        for word in QUALIFIERS {
            if starts_with_keyword(text, word) {
                text = text[word.len()..].trim_start();
                continue 'outer;
            }
        }
        break;
    }
    text
}

/// 返回类型是否是不带指针的 `void`。
fn is_void_type(text: &str) -> bool {
    let text = text.trim();
    text == "void"
}

/// 是否是控制流关键字：`(` 前的这些名字不是函数。
fn is_control_keyword(name: &str) -> bool {
    matches!(
        name,
        "if" | "for"
            | "while"
            | "switch"
            | "catch"
            | "return"
            | "sizeof"
            | "alignof"
            | "decltype"
            | "static_assert"
            | "do"
            | "else"
            | "try"
            | "lock"
            | "using"
            | "foreach"
            | "fixed"
            | "checked"
            | "unchecked"
            | "nameof"
            | "when"
            | "throw"
    )
}

/// 属性或修饰宏：其括号不是参数表，跳过它们继续找函数名。
fn is_attribute_keyword(name: &str) -> bool {
    matches!(
        name,
        "__attribute__" | "__attribute" | "__declspec" | "alignas" | "noexcept" | "requires"
    )
}

/// 不允许出现在返回类型中的词。
fn is_invalid_prefix_word(word: &str) -> bool {
    matches!(
        word,
        "return"
            | "new"
            | "throw"
            | "delete"
            | "goto"
            | "case"
            | "else"
            | "do"
            | "try"
            | "using"
            | "typedef"
            | "namespace"
    )
}

/// `text` 是否以关键词 `word` 开头（后面是结尾或非标识符字符）。
fn starts_with_keyword(text: &str, word: &str) -> bool {
    text.starts_with(word)
        && text[word.len()..]
            .chars()
            .next()
            .is_none_or(|ch| !is_ident_char(ch))
}

/// 标识符字符。
fn is_ident_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_' || ch == '$'
}

/// 找出 `from` 之后第一个不在引号内的 `(`。
fn find_open(chars: &[char], from: usize) -> Option<usize> {
    let mut quote: Option<char> = None;
    let mut escaped = false;
    let mut index = from;
    while index < chars.len() {
        let ch = chars[index];
        if let Some(mark) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == mark {
                quote = None;
            }
        } else {
            match ch {
                '"' | '\'' => quote = Some(ch),
                '(' => return Some(index),
                ';' | '{' | '}' => return None,
                _ => {}
            }
        }
        index += 1;
    }
    None
}

/// 从 `open` 处的 `(` 找到配对的 `)`。
fn matching_close(chars: &[char], open: usize) -> Option<usize> {
    let mut depth = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (index, &ch) in chars.iter().enumerate().skip(open) {
        if let Some(mark) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == mark {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// 按顶层分隔符 `separator` 切分，忽略括号、方括号、花括号、尖括号和引号内的分隔符。
fn split_top_level(text: &str, separator: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let (mut paren, mut bracket, mut brace, mut angle) = (0i32, 0i32, 0i32, 0i32);
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for ch in text.chars() {
        if let Some(mark) = quote {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == mark {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                current.push(ch);
            }
            '(' => {
                paren += 1;
                current.push(ch);
            }
            ')' => {
                paren -= 1;
                current.push(ch);
            }
            '[' => {
                bracket += 1;
                current.push(ch);
            }
            ']' => {
                bracket -= 1;
                current.push(ch);
            }
            '{' => {
                brace += 1;
                current.push(ch);
            }
            '}' => {
                brace -= 1;
                current.push(ch);
            }
            '<' => {
                angle += 1;
                current.push(ch);
            }
            '>' => {
                angle -= 1;
                current.push(ch);
            }
            _ if ch == separator && paren == 0 && bracket == 0 && brace == 0 && angle == 0 => {
                parts.push(std::mem::take(&mut current));
            }
            _ => current.push(ch),
        }
    }
    parts.push(current);
    parts
}

/// 从一个参数声明中取出参数名；没有名字（如只有类型）时返回 `None`。
fn param_name(param: &str) -> Option<String> {
    let text = strip_default(param);
    let mut text = text.trim().to_owned();
    while let Some(stripped) = strip_trailing_array(&text) {
        text = stripped.to_owned();
    }
    let text = text.trim();
    if text.is_empty() || text == "..." || text == "void" {
        return None;
    }
    if let Some(name) = function_pointer_name(text) {
        return Some(name);
    }
    let chars: Vec<char> = text.chars().collect();
    let mut tokens: Vec<(usize, String)> = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if is_ident_char(chars[index]) {
            let start = index;
            while index < chars.len() && is_ident_char(chars[index]) {
                index += 1;
            }
            tokens.push((start, chars[start..index].iter().collect()));
        } else {
            index += 1;
        }
    }
    let usable: Vec<&(usize, String)> = tokens
        .iter()
        .filter(|(start, word)| {
            !is_qualifier_word(word)
                && !is_control_keyword(word)
                && chars[..*start]
                    .iter()
                    .rev()
                    .find(|ch| !ch.is_whitespace())
                    .is_none_or(|ch| !matches!(ch, ':' | '.' | '>'))
        })
        .collect();
    if usable.len() < 2 {
        return None;
    }
    let (start, last) = usable[usable.len() - 1];
    if is_builtin_type_word(last) {
        return None;
    }
    let _ = start;
    Some(last.clone())
}

/// 参数函数指针写法 `void (*callback)(int)` 中取 `callback`。
fn function_pointer_name(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    let open = chars.iter().position(|ch| *ch == '(')?;
    let close = matching_close(&chars, open)?;
    let inside: String = chars[open + 1..close].iter().collect();
    let mut pretty = inside.trim();
    pretty = pretty.strip_prefix('*').or_else(|| pretty.strip_prefix('&')).unwrap_or(pretty);
    let pretty = pretty
        .trim()
        .strip_suffix("const")
        .map_or(pretty.trim(), str::trim);
    if pretty.is_empty() || !pretty.chars().all(is_ident_char) {
        return None;
    }
    if is_qualifier_word(pretty) || is_builtin_type_word(pretty) {
        return None;
    }
    Some(pretty.to_owned())
}

/// 去掉参数声明中的默认值 `= ...`。
fn strip_default(param: &str) -> &str {
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut brace = 0i32;
    let mut angle = 0i32;
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for (at, ch) in param.char_indices() {
        if let Some(mark) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == mark {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => paren += 1,
            ')' => paren -= 1,
            '[' => bracket += 1,
            ']' => bracket -= 1,
            '{' => brace += 1,
            '}' => brace -= 1,
            '<' => angle += 1,
            '>' => angle -= 1,
            '=' if paren == 0 && bracket == 0 && brace == 0 && angle == 0 => {
                return &param[..at];
            }
            _ => {}
        }
    }
    param
}

/// 去掉参数末尾的数组下标 `[...]`。
fn strip_trailing_array(text: &str) -> Option<&str> {
    let trimmed = text.trim_end();
    if !trimmed.ends_with(']') {
        return None;
    }
    let open = trimmed.rfind('[')?;
    Some(trimmed[..open].trim_end())
}

/// 是否是限定符（不算作参数名的类型部分）。
fn is_qualifier_word(word: &str) -> bool {
    matches!(
        word,
        "const"
            | "volatile"
            | "mutable"
            | "constexpr"
            | "consteval"
            | "constinit"
            | "static"
            | "extern"
            | "inline"
            | "virtual"
            | "explicit"
            | "friend"
            | "register"
            | "restrict"
            | "struct"
            | "class"
            | "enum"
            | "union"
            | "typename"
            | "final"
            | "override"
            | "noexcept"
            | "public"
            | "private"
            | "protected"
    )
}

/// 是否是内置类型词：不能单独作为参数名。
fn is_builtin_type_word(word: &str) -> bool {
    matches!(
        word,
        "void"
            | "bool"
            | "char"
            | "wchar_t"
            | "char8_t"
            | "char16_t"
            | "char32_t"
            | "short"
            | "int"
            | "long"
            | "float"
            | "double"
            | "signed"
            | "unsigned"
            | "auto"
            | "_Bool"
            | "var"
            | "dynamic"
            | "string"
            | "object"
    )
}

/// 取一段文本中的全部标识符。
fn identifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if is_ident_char(chars[index]) {
            let start = index;
            while index < chars.len() && is_ident_char(chars[index]) {
                index += 1;
            }
            out.push(chars[start..index].iter().collect());
        } else {
            index += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(source: &str) -> Vec<String> {
        source.lines().map(str::to_owned).collect()
    }

    fn parse(source: &str) -> Option<Signature> {
        parse_function(&lines(source))
    }

    #[test]
    fn parses_c_function() {
        let signature = parse("int add(int a, int b) {").unwrap();
        assert_eq!(signature.params, vec!["a", "b"]);
        assert!(signature.returns);
    }

    #[test]
    fn parses_void_and_unnamed_parameters() {
        let signature = parse("static void log_message(const char *text, int) {").unwrap();
        assert_eq!(signature.params, vec!["text"]);
        assert!(!signature.returns);
    }

    #[test]
    fn parses_multiline_cpp_method() {
        let signature = parse(
            "std::string join(const std::vector<std::string>& parts,\n                 const std::string& sep,\n                 bool trim) const override {",
        )
        .unwrap();
        assert_eq!(signature.params, vec!["parts", "sep", "trim"]);
        assert!(signature.returns);
    }

    #[test]
    fn parses_default_arguments_and_arrays() {
        let signature =
            parse("void fill(char *buffer, int length = 16, const int values[4] = {1, 2, 3, 4});")
                .unwrap();
        assert_eq!(signature.params, vec!["buffer", "length", "values"]);
        assert!(!signature.returns);
    }

    #[test]
    fn parses_function_pointer_parameter() {
        let signature = parse("int each(void (*callback)(int, int), void *user) {").unwrap();
        assert_eq!(signature.params, vec!["callback", "user"]);
        assert!(signature.returns);
    }

    #[test]
    fn parses_trailing_return_type_and_template() {
        let signature =
            parse("template <typename T>\nauto value(T input) const -> const T& {").unwrap();
        assert_eq!(signature.params, vec!["input"]);
        assert!(signature.returns);
        let signature = parse("auto reset() -> void {").unwrap();
        assert!(signature.params.is_empty());
        assert!(!signature.returns);
    }

    #[test]
    fn parses_constructor_and_out_of_class_definition() {
        let signature = parse("Widget::Widget(int width, int height) : width_(width), height_(height) {")
            .unwrap();
        assert_eq!(signature.params, vec!["width", "height"]);
        assert!(!signature.returns);
        let signature = parse("void Widget::reset() {").unwrap();
        assert!(signature.params.is_empty());
        assert!(!signature.returns);
        let signature = parse("~Widget() {").unwrap();
        assert!(!signature.returns);
    }

    #[test]
    fn rejects_control_flow_and_calls() {
        assert!(parse("if (ready) {").is_none());
        assert!(parse("    foo(a, b);").is_none());
        assert!(parse("return compute(a, b);").is_none());
        assert!(parse("obj.method(a);").is_none());
        assert!(parse("ns::helper(a);").is_none());
        assert!(parse("int x = foo(a);").is_none());
        assert!(parse("while (next()) {").is_none());
    }

    #[test]
    fn templates_are_valid_snippet_sources() {
        let signature = parse("int add(int a, int b) {").unwrap();
        let body = comment_body(&signature);
        assert_eq!(
            body,
            "/**\n * @brief $1\n * @param a $2\n * @param b $3\n * @return $4\n */\n"
        );
        assert!(winc_editor::snippet::Snippet::parse_checked(&body).is_some());
        assert!(winc_editor::snippet::Snippet::parse_checked(&generic_body()).is_some());
    }

    #[test]
    fn empty_signature_has_only_brief() {
        let signature = parse("void tick() {").unwrap();
        let body = comment_body(&signature);
        assert_eq!(body, "/**\n * @brief $1\n */\n");
    }

    #[test]
    fn snippet_keeps_indent_and_next_line() {
        use winc_editor::snippet::{Snippet, Variable};
        let signature = parse("    int add(int a, int b) {").unwrap();
        let body = comment_body(&signature);
        let expanded = Snippet::parse(&body).expand("    ", "    ", |_| Variable::Unavailable);
        assert_eq!(
            expanded.text,
            "/**\n     * @brief \n     * @param a \n     * @param b \n     * @return \n     */\n    "
        );
    }
}
