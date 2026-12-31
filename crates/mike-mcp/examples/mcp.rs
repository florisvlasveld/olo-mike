//! Lists one MCP server's tools and makes one call that only reads.
//!
//! ```sh
//! cargo run --release -p mike-mcp --example mcp -- --url http://127.0.0.1:7486/mcp \
//!     --token-file ~/.vea/mcp-http-token --call vea-search '{"query": "release", "limit": 3}'
//! cargo run --release -p mike-mcp --example mcp -- --command my-mcp-server --arg --stdio
//! cargo run --release -p mike-mcp --example mcp -- --url https://example.com/mcp --oauth --sign-in
//! ```
//!
//! `--call TOOL [JSON]` runs only a tool whose policy is Allow (one the server
//! marks read-only): this program never says yes for the person. A result
//! the server marks sensitive isn't printed.

use std::time::Instant;

use mike_mcp::{Consent, Mcp, Options, Policy, ServerConfig};

fn usage() -> ! {
    eprintln!(
        "usage: mcp (--url URL [--token-file FILE | --oauth [--client-id ID] [--sign-in]] | --command PROGRAM [--arg ARG]...)\n           [--name NAME] [--timeout SECONDS] [--call TOOL [JSON]]"
    );
    std::process::exit(2)
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let mut config = ServerConfig::default();
    let mut name = "server".to_owned();
    let mut call: Option<(String, serde_json::Value)> = None;
    let mut sign_in = false;
    let mut args = std::env::args().skip(1).peekable();
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| usage());
        match arg.as_str() {
            "--url" => config.url = Some(value()),
            "--command" => config.command = Some(value()),
            "--arg" => config.args.push(value()),
            "--token-file" => config.token_file = Some(value().into()),
            "--oauth" => config.oauth = true,
            "--client-id" => config.client_id = Some(value()),
            "--sign-in" => sign_in = true,
            "--name" => name = value(),
            "--timeout" => config.timeout_s = Some(value().parse().unwrap_or_else(|_| usage())),
            "--call" => {
                let tool = value();
                let input = match args.peek() {
                    Some(next) if !next.starts_with("--") => serde_json::from_str(&args.next().unwrap()).unwrap_or_else(|e| {
                        eprintln!("the arguments aren't JSON: {e}");
                        std::process::exit(2)
                    }),
                    _ => serde_json::json!({}),
                };
                call = Some((tool, input));
            }
            _ => usage(),
        }
    }
    if config.url.is_none() && config.command.is_none() {
        usage();
    }
    let options = Options::default();

    if sign_in {
        let signed = mike_mcp::sign_in(&name, &config, &options, |address| {
            println!("Open this address to sign in to {name}:\n\n  {address}\n");
        })
        .await;
        match signed {
            Ok(()) => println!("Signed in."),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
    }

    let started = Instant::now();
    let mcp = Mcp::connect_with(&[(name.clone(), config)], options).await;
    let took = started.elapsed();
    for failure in mcp.failures() {
        eprintln!("Couldn't connect: {failure}{}", if failure.needs_sign_in() { " (sign in with --sign-in)" } else { "" });
    }
    for warning in mcp.warnings() {
        eprintln!("{warning}");
    }
    if mcp.servers().is_empty() {
        std::process::exit(1);
    }
    let tools = mcp.tools();
    let allowed = tools.iter().filter(|t| t.policy == Policy::Allow).count();
    println!("Connected to {name} in {} ms: {} tools, {allowed} of them read-only.", took.as_millis(), tools.len());
    for tool in tools {
        let policy = match tool.policy {
            Policy::Allow => "runs",
            Policy::Ask => "asks",
            Policy::Refuse => "refused",
        };
        let destructive = if tool.hints.destructive == Some(true) && tool.policy != Policy::Allow { ", destructive" } else { "" };
        println!("  {:<48} {policy}{destructive}", tool.qualified);
    }
    let definitions: usize = tools.iter().map(|t| t.description.len() + t.input_schema.to_string().len()).sum();
    println!("Tool definitions: {} KB of descriptions and schemas.", definitions / 1024);
    for (server, text) in mcp.instructions() {
        println!("{server}'s instructions: {} characters.", text.chars().count());
    }

    if let Some((tool, input)) = call {
        let qualified = mcp.tools().iter().find(|t| t.name == tool || t.qualified == tool).map(|t| t.qualified.clone()).unwrap_or(tool);
        match mcp.call(&qualified, input, Consent::NotAsked, None).await {
            Ok(out) => {
                println!(
                    "\n{qualified}: {} ms, {} characters{}, {}{}",
                    out.elapsed.as_millis(),
                    out.chars,
                    if out.left_out > 0 { format!(" ({} cut)", out.left_out) } else { String::new() },
                    if out.is_error { "an error" } else { "a result" },
                    if out.sensitivity.is_sensitive() { format!(", marked {:?}", out.sensitivity) } else { String::new() },
                );
                if out.sensitivity.is_sensitive() {
                    println!("(Not shown: the server marked it sensitive.)");
                } else {
                    let shown: String = out.text.chars().take(1500).collect();
                    println!("{shown}{}", if out.text.chars().count() > 1500 { "\n…" } else { "" });
                }
            }
            Err(e) => {
                eprintln!("\n{qualified}: {e} ({} ms)", e.elapsed.as_millis());
                std::process::exit(1);
            }
        }
    }
    mcp.close().await;
}
