use finda_core::errors::{FindAError, Result};
use finda_core::models::{FileType, SearchMode, SearchRequest};

use super::AppContext;
use crate::output::json::{human_size, JsonEnvelope};
use crate::SearchArgs;

pub fn run(ctx: &AppContext, args: &SearchArgs, json: bool) -> Result<()> {
    let mode = SearchMode::parse(args.mode.as_deref().unwrap_or("auto"))?;
    let file_type = FileType::parse(args.file_type.as_deref().unwrap_or("all"))?;
    let request = SearchRequest {
        query: args.query.clone(),
        mode,
        root: args.root.clone(),
        extension: args.extension.clone(),
        file_type,
        case_sensitive: args.case_sensitive,
        content: args.content,
        limit: args.limit,
        offset: args.offset,
    };
    let response = ctx.engine.search(&request)?;

    if json {
        JsonEnvelope::success("search", &response).emit();
        return Ok(());
    }

    if response.results.is_empty() {
        println!("0 results");
    } else {
        for result in &response.results {
            println!(
                "{}\t{}\t{}\t{}",
                result.name,
                result.path,
                result.file_type.as_str(),
                human_size(result.size)
            );
        }
    }
    println!(
        "{} results  {}  {} ms",
        response.total, response.mode, response.elapsed_ms
    );
    Ok(())
}

/// 引数レベルの検証を CLI 側でも行い、エンジンへ渡す前に拒否する。
pub fn validate_args(args: &SearchArgs) -> Result<()> {
    if args.query.trim().is_empty() {
        return Err(FindAError::argument("query must not be empty"));
    }
    if args.limit == 0 || args.limit > 10_000 {
        return Err(FindAError::argument("limit must be between 1 and 10000"));
    }
    Ok(())
}
