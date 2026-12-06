use crate::errors::{FindAError, Result};
use crate::models::{MatchKind, QueryTerm, SearchRequest, ValidatedQuery};

const AND_OPERATOR: &str = " AND ";
const OR_OPERATOR: &str = " OR ";

/// ユーザー入力を検証し、内部で扱いやすい形に正規化する。
///
/// 検索構文:
/// - `*`：全件
/// - `^word`：前方一致
/// - `word$`：完全一致
/// - `word`：部分一致（既定）
/// - `A AND B`：両方に一致（AND が OR より優先）
/// - `A OR B`：どちらかに一致
///
/// 演算子は大文字で、前後に空白が必要。小文字の `and` / `or` は通常の文字列。
pub fn validate(request: &SearchRequest) -> Result<ValidatedQuery> {
    let raw = request.query.trim();
    if raw.is_empty() {
        return Err(FindAError::argument("query must not be empty"));
    }
    if raw.chars().count() > 512 {
        return Err(FindAError::argument("query is too long (max 512 characters)"));
    }
    if request.limit == 0 || request.limit > 10_000 {
        return Err(FindAError::argument("limit must be between 1 and 10000"));
    }

    // OR で枝を分け、各枝を AND で分ける（AND が優先）。
    let clauses: Vec<Vec<QueryTerm>> = if raw.contains(OR_OPERATOR) {
        raw.split(OR_OPERATOR)
            .map(|group| parse_group(group, request.case_sensitive))
            .collect::<Result<Vec<_>>>()?
    } else if raw.contains(AND_OPERATOR) {
        vec![parse_group(raw, request.case_sensitive)?]
    } else {
        vec![vec![parse_term(raw, request.case_sensitive)?]]
    };

    if clauses.is_empty() || clauses.iter().any(|clause| clause.is_empty()) {
        return Err(FindAError::argument(
            "empty term around AND / OR operator",
        ));
    }
    let first = &clauses[0][0];

    let extension = request
        .extension
        .as_ref()
        .map(|ext| ext.trim().trim_start_matches('.').to_ascii_lowercase())
        .filter(|ext| !ext.is_empty());

    let root = request
        .root
        .as_ref()
        .map(|root| crate::normalize_path(root))
        .filter(|root| !root.is_empty());

    Ok(ValidatedQuery {
        original: raw.to_string(),
        needle: first.needle.clone(),
        root,
        extension,
        file_type: request.file_type,
        case_sensitive: request.case_sensitive,
        match_kind: first.match_kind,
        limit: request.limit,
        offset: request.offset,
        content: request.content,
        clauses,
    })
}

fn parse_group(group: &str, case_sensitive: bool) -> Result<Vec<QueryTerm>> {
    group
        .split(AND_OPERATOR)
        .map(|term| parse_term(term, case_sensitive))
        .collect()
}

fn parse_term(raw: &str, case_sensitive: bool) -> Result<QueryTerm> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(FindAError::argument("empty search term"));
    }
    let (needle, match_kind) = if raw == "*" {
        ("*".to_string(), MatchKind::All)
    } else if let Some(rest) = raw.strip_prefix('^') {
        if rest.is_empty() {
            return Err(FindAError::argument("prefix query needs a value after '^'"));
        }
        (rest.to_string(), MatchKind::Prefix)
    } else if let Some(rest) = raw.strip_suffix('$') {
        if rest.is_empty() {
            return Err(FindAError::argument("exact query needs a value before '$'"));
        }
        (rest.to_string(), MatchKind::Exact)
    } else {
        (raw.to_string(), MatchKind::Contains)
    };
    let needle = if case_sensitive {
        needle
    } else {
        needle.to_lowercase()
    };
    Ok(QueryTerm {
        needle,
        match_kind,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{FileType, SearchMode};

    fn base(query: &str) -> SearchRequest {
        SearchRequest {
            mode: SearchMode::Auto,
            file_type: FileType::All,
            ..SearchRequest::new(query)
        }
    }

    #[test]
    fn detects_match_kinds() {
        assert_eq!(validate(&base("report")).unwrap().match_kind, MatchKind::Contains);

        let prefix = base("^repo");
        assert_eq!(validate(&prefix).unwrap().match_kind, MatchKind::Prefix);
        assert_eq!(validate(&prefix).unwrap().needle, "repo");

        let exact = base("report.pdf$");
        assert_eq!(validate(&exact).unwrap().match_kind, MatchKind::Exact);

        let all = base("*");
        assert_eq!(validate(&all).unwrap().match_kind, MatchKind::All);
    }

    #[test]
    fn parses_and_or_with_precedence() {
        let query = validate(&base("^report AND pdf$ OR notes")).unwrap();
        assert_eq!(query.clauses.len(), 2);
        assert_eq!(query.clauses[0].len(), 2);
        assert_eq!(query.clauses[0][0].match_kind, MatchKind::Prefix);
        assert_eq!(query.clauses[0][1].match_kind, MatchKind::Exact);
        assert_eq!(query.clauses[1][0].needle, "notes");

        let and_only = validate(&base("report AND pdf")).unwrap();
        assert_eq!(and_only.clauses.len(), 1);
        assert_eq!(and_only.clauses[0].len(), 2);
    }

    #[test]
    fn lowercase_operators_are_literal() {
        let query = validate(&base("report and pdf")).unwrap();
        assert_eq!(query.clauses.len(), 1);
        assert_eq!(query.clauses[0].len(), 1);
        assert_eq!(query.clauses[0][0].needle, "report and pdf");
    }

    #[test]
    fn rejects_invalid_requests() {
        assert!(validate(&base("   ")).is_err());
        assert!(validate(&base("a AND  AND b")).is_err());
        assert!(validate(&base("a OR  OR b")).is_err());

        let zero = SearchRequest {
            limit: 0,
            ..base("a")
        };
        assert!(validate(&zero).is_err());
        let too_many = SearchRequest {
            limit: 10_001,
            ..base("a")
        };
        assert!(validate(&too_many).is_err());
    }

    #[test]
    fn normalizes_extension_and_case() {
        let req = SearchRequest {
            extension: Some(".PDF".to_string()),
            ..base("Report")
        };
        let query = validate(&req).unwrap();
        assert_eq!(query.extension.as_deref(), Some("pdf"));
        assert_eq!(query.needle, "report");
    }
}
