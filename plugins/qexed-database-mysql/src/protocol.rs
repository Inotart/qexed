//! SPI 协议层：参数化 SQL 构造、注入防护与 MySQL `Value` ↔ JSON 双向映射。
//!
//! 所有用户输入一律通过 prepared statement 的位置参数 `?` 绑定，
//! 绝不把请求中的值拼接进 SQL 文本。

use mysql_async::{Params, Row, Value, consts::ColumnType};
use serde_json::{Map, Number, Value as JsonValue};

use crate::error::{BackendError, ErrorCode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SqlKind {
    Read,
    Write,
}

#[derive(Debug, Clone)]
pub struct PreparedSql {
    pub sql: String,
    pub params: Params,
}

/// 校验单条 SQL 并统计位置参数占位符数量。
///
/// 拒绝：空语句、NUL 字节、多语句（`;` 后仍有有效内容）、以及引号未闭合。
fn scan_sql(sql: &str) -> Result<(SqlKind, usize), BackendError> {
    if sql.trim().is_empty() || sql.contains('\0') {
        return Err(BackendError::new(
            ErrorCode::InvalidSql,
            "SQL must be non-empty and must not contain NUL bytes",
        ));
    }
    let mut quote: Option<u8> = None;
    let mut placeholders = 0usize;
    let bytes = sql.as_bytes();
    let mut idx = 0usize;
    let mut first_token: Option<String> = None;

    while idx < bytes.len() {
        let b = bytes[idx];
        if let Some(q) = quote {
            if b == b'\\' && q != b'`' {
                idx += 2;
                continue;
            }
            if b == q {
                if bytes.get(idx + 1) == Some(&q) {
                    idx += 2;
                    continue;
                }
                quote = None;
            }
            idx += 1;
            continue;
        }
        match b {
            b'\'' | b'"' | b'`' => {
                quote = Some(b);
                idx += 1;
            }
            b'?' => {
                placeholders += 1;
                idx += 1;
            }
            b';' => {
                let rest = &sql[idx + 1..];
                if !is_blank_or_comment(rest) {
                    return Err(BackendError::new(
                        ErrorCode::MultipleStatements,
                        "multiple SQL statements are not allowed",
                    ));
                }
                break;
            }
            _ => {
                if first_token.is_none() && (b.is_ascii_alphabetic() || b == b'_') {
                    let start = idx;
                    while idx < bytes.len()
                        && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_')
                    {
                        idx += 1;
                    }
                    first_token = Some(sql[start..idx].to_ascii_uppercase());
                    continue;
                }
                idx += 1;
            }
        }
    }
    if quote.is_some() {
        return Err(BackendError::new(
            ErrorCode::InvalidSql,
            "unterminated SQL string literal",
        ));
    }
    let kind = match first_token.as_deref() {
        Some("SELECT" | "WITH" | "SHOW" | "DESC" | "DESCRIBE" | "EXPLAIN") => SqlKind::Read,
        _ => SqlKind::Write,
    };
    Ok((kind, placeholders))
}

fn is_blank_or_comment(mut s: &str) -> bool {
    loop {
        s = s.trim_start();
        if s.is_empty() {
            return true;
        }
        if s.starts_with("-- ") || s.starts_with('#') {
            s = s.split_once('\n').map_or("", |(_, tail)| tail);
            continue;
        }
        if let Some(rest) = s.strip_prefix("/*") {
            match rest.split_once("*/") {
                Some((_, tail)) => {
                    s = tail;
                    continue;
                }
                None => return true,
            }
        }
        return false;
    }
}

/// 构造 `query` 的只读参数化语句。
pub fn prepare_query(
    sql: &str,
    params: Option<&JsonValue>,
) -> Result<PreparedSql, BackendError> {
    prepare_statement(sql, params, true)
}

/// 构造 `execute` / `transaction` 的参数化语句。
pub fn prepare_execute(
    sql: &str,
    params: Option<&JsonValue>,
) -> Result<PreparedSql, BackendError> {
    prepare_statement(sql, params, false)
}

fn prepare_statement(
    sql: &str,
    params: Option<&JsonValue>,
    require_read_only: bool,
) -> Result<PreparedSql, BackendError> {
    let (kind, placeholders) = scan_sql(sql)?;
    if require_read_only && kind != SqlKind::Read {
        return Err(BackendError::new(
            ErrorCode::InvalidSql,
            "query only accepts read-only statements (SELECT/WITH/SHOW/DESC/EXPLAIN)",
        ));
    }
    let values = parse_params(params)?;
    if values.len() != placeholders {
        return Err(BackendError::new(
            ErrorCode::ParameterCountMismatch,
            format!(
                "SQL expects {placeholders} positional `?` parameters, got {}",
                values.len()
            ),
        ));
    }
    Ok(PreparedSql {
        sql: sql.to_string(),
        params: Params::Positional(values),
    })
}

/// 将 JSON 数组转为 MySQL 位置参数；对象/数组类型参数序列化为 JSON 字符串绑定。
pub fn parse_params(
    params: Option<&JsonValue>,
) -> Result<Vec<Value>, BackendError> {
    let Some(value) = params else {
        return Ok(Vec::new());
    };
    let JsonValue::Array(items) = value else {
        return Err(BackendError::new(
            ErrorCode::InvalidParameter,
            "`params` must be a JSON array of positional values",
        ));
    };
    items.iter().map(json_to_mysql).collect()
}

fn json_to_mysql(value: &JsonValue) -> Result<Value, BackendError> {
    Ok(match value {
        JsonValue::Null => Value::NULL,
        JsonValue::Bool(b) => Value::Int(i64::from(*b)),
        JsonValue::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Int(i)
            } else if let Some(u) = n.as_u64() {
                Value::UInt(u)
            } else if let Some(f) = n.as_f64() {
                Value::Double(f)
            } else {
                return Err(BackendError::new(
                    ErrorCode::InvalidParameter,
                    "unsupported numeric parameter",
                ));
            }
        }
        JsonValue::String(s) => Value::Bytes(s.as_bytes().to_vec()),
        JsonValue::Array(_) | JsonValue::Object(_) => {
            Value::Bytes(serde_json::to_vec(value)?)
        }
    })
}

/// 将 MySQL 单元格转为 JSON；JSON 列按文本解析为结构化值。
#[must_use]
pub fn mysql_to_json(value: &Value, column_type: ColumnType) -> JsonValue {
    match value {
        Value::NULL => JsonValue::Null,
        Value::Int(i) => JsonValue::Number(Number::from(*i)),
        Value::UInt(u) => JsonValue::Number(Number::from(*u)),
        Value::Float(f) => Number::from_f64(f64::from(*f))
            .map_or(JsonValue::Null, JsonValue::Number),
        Value::Double(f) => {
            Number::from_f64(*f).map_or(JsonValue::Null, JsonValue::Number)
        }
        Value::Bytes(bytes) => {
            if column_type == ColumnType::MYSQL_TYPE_JSON
                || column_type == ColumnType::MYSQL_TYPE_BLOB
            {
                if let Ok(text) = std::str::from_utf8(bytes) {
                    if let Ok(parsed) = serde_json::from_str::<JsonValue>(text) {
                        return parsed;
                    }
                    return JsonValue::String(text.to_string());
                }
                return JsonValue::String(format!("0x{}", hex_encode(bytes)));
            }
            JsonValue::String(String::from_utf8_lossy(bytes).into_owned())
        }
        other => JsonValue::String(format!("{other:?}")),
    }
}

fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(char::from(HEX[(b >> 4) as usize]));
        out.push(char::from(HEX[(b & 0x0f) as usize]));
    }
    out
}

/// 将一行结果映射为列名 → JSON 值对象。
#[must_use]
pub fn row_to_json(row: &Row) -> Map<String, JsonValue> {
    let mut map = Map::new();
    for (idx, col) in row.columns_ref().iter().enumerate() {
        let value = row.as_ref(idx).map_or(JsonValue::Null, |v| {
            mysql_to_json(v, col.column_type())
        });
        map.insert(col.name_str().into_owned(), value);
    }
    map
}
